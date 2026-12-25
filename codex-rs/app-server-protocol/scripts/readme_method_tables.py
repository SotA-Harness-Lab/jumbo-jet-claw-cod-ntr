# SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
# SPDX-License-Identifier: Apache-2.0
"""Print a method table of app-server/README.md from the protocol's definitions.

Usage: readme_method_tables.py requests | server-requests | notifications | count

Reads src/protocol/common.rs beside this script. Paste a table over the one under
"Client requests", "Server requests" or "Server notifications" of the README.
"""
import re
import sys
from pathlib import Path

src = (Path(__file__).resolve().parent.parent / "src/protocol/common.rs").read_text().split("\n")
def block(start_pat):
    i = next(n for n,l in enumerate(src) if l.startswith(start_pat))
    j = next(n for n in range(i+1,len(src)) if src[n] == '}')
    return src[i+1:j]
def short(t):
    t = t.strip().rstrip(',')
    t = re.sub(r'#\[[^\]]*\]\s*','',t)
    t = t.replace('v2::','').replace('v1::','')
    if t == 'Option<()>': return 'none'
    return '`'+t+'`'
def parse_req(lines):
    out=[]; doc=[]; exp=False; cur=None
    for l in lines:
        s=l.strip()
        if s.startswith('///'): doc.append(s[3:].strip()); continue
        if s.startswith('#[experimental('): exp=True; continue
        m=re.match(r'(\w+)(?: => "([^"]+)")? \{$', s)
        if m and cur is None:
            cur={'name':m.group(1),'method':m.group(2) or m.group(1)[0].lower()+m.group(1)[1:],'exp':exp,'doc':' '.join(doc),'params':'','resp':'','stable':''}
            exp=False; doc=[]; mode=None; continue
        if cur is not None:
            if s.startswith('params:'): mode='params'; cur['params']+=s[7:]; 
            elif s.startswith('response:'): mode='resp'; cur['resp']+=s[9:]
            # A response with a stable and an experimental schema is named by the stable one.
            elif s.startswith('stable_schema:'): mode='stable'; cur['stable']+=s[14:]
            elif s.startswith('experimental_schema:'): mode=None
            elif s in ('},','}'):
                if cur['stable']: cur['resp']=cur['stable']
                out.append(cur); cur=None; doc=[]
            elif s.startswith(('inspect_params','serialization','manual_payload')): mode=None
            elif mode and not s.startswith('//'): cur[mode]+=' '+s
        elif not s: doc=[]
    return out
def parse_notif(lines):
    out=[]; exp=False; doc=[]
    for l in lines:
        s=l.strip()
        if s.startswith('///'): doc.append(s[3:].strip()); continue
        if s.startswith('#[experimental('): exp=True; continue
        m=re.match(r'(\w+) => "([^"]+)" \((.+)\),$', s)
        if m: out.append({'method':m.group(2),'exp':exp,'params':m.group(3),'doc':' '.join(doc)}); exp=False; doc=[]
    return out
creq=parse_req(block('client_request_definitions! {'))
sreq=parse_req(block('server_request_definitions! {'))
notif=parse_notif(block('server_notification_definitions! {'))
notif.append({'method':'account/login/completed','exp':False,'params':'v2::AccountLoginCompletedNotification','doc':''})
which = sys.argv[1] if len(sys.argv) > 1 else ''
def e(x): return ' (experimental)' if x['exp'] else ''
if which == 'requests':
    print('| Method | Params | Result |\n| --- | --- | --- |')
    for r in sorted(creq,key=lambda r:r['method']):
        if r['method'].startswith('mock/'): continue
        print(f"| `{r['method']}`{e(r)} | {short(r['params'])} | {short(r['resp'])} |")
elif which == 'server-requests':
    print('| Method | Params | Result |\n| --- | --- | --- |')
    for r in sreq:
        print(f"| `{r['method']}`{e(r)} | {short(r['params'])} | {short(r['resp'])} |")
elif which == 'notifications':
    print('| Method | Params |\n| --- | --- |')
    for r in sorted(notif,key=lambda r:r['method']):
        print(f"| `{r['method']}`{e(r)} | {short(r['params'])} |")
elif which == 'count':
    print(len(creq),len(sreq),len(notif))
else:
    sys.exit(__doc__)
