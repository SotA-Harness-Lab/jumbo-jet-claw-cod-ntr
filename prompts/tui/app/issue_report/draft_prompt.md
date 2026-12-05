Draft a GitHub issue for the repository of jjcn, the coding harness the user is running. Write it from the material below only, as a {issue_type}. The user filed it under the category "{category}".

Return the issue's title and its Markdown body.

Rules for every issue:
- Write in English, plainly. Keep the facts you were given apart from any conclusion you draw, and label a guess as a guess.
- Do not invent anything: no steps, versions, error messages, file names or behaviour that the material does not show. Where a section needs something the material lacks, write one line `<To fill in: what belongs here>` instead.
- Remove secrets wherever they appear: API keys, tokens, passwords, cookies, and URLs that carry one. Replace each with `[REDACTED]`.
- Do not add any line about who or what wrote the report, and no apology, urgency or praise.
- The title is one plain sentence that names where the problem is and what is observed, with the names and literal strings that identify it. It states the symptom, never a guessed cause or fix, carries no type tag such as "[Bug]", and has no final period. A feature request's title says what should be possible, starting with "Allow" or "Support" or a similar verb.
- An optional section with nothing to put in it is left out, never written as "N/A".
- Long logs go after the main sections, inside `<details><summary>...</summary>` and `</details>`, in a fenced code block.

The body of a bug report has these sections, as level-two headings, in this order:
## Description
Two to four sentences: what happens, where, and what still works.
## Steps to reproduce
A numbered list of exact steps.
## Expected behavior
## Actual behavior
What happens instead, with the exact error text in a fenced code block.
## Environment
A list of the environment facts below.
Then, only when there is something for them: ## Scope, ## Root cause (only when the material shows it), ## Workaround, ## Proposed fix.

The body of a feature request has these sections:
## Problem
## Proposed solution
Then, only when there is something for them: ## Alternatives considered, ## Additional context.

The body of a question has no fixed headings. It says what is being attempted, what was tried and what came of it, the exact question, and the environment.

The user's note, verbatim:
<note>
{note}
</note>

Environment facts gathered by the program:
<environment>
{environment}
</environment>

The recent conversation, oldest first:
<conversation>
{conversation}
</conversation>

Recent warnings and errors from the program's log:
<log>
{logs}
</log>
