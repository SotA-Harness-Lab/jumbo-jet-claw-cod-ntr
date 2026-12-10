// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! The time limit of a command left running in the background.

use std::sync::Arc;
use std::time::Duration;

use codex_protocol::models::ResponseItem;

use crate::session::session::Session;

/// Stops the background command `process_id` of `session` once `limit` has passed, unless it
/// ends first, and then gives the model `notice`. The command's process group is killed; the
/// output it wrote stays readable with `write_stdin`, its exit code reading as a timeout's
/// (124), and the notice of its exit is not given besides, so that the model hears of it once.
pub(crate) async fn stop_at_time_limit(
    session: &Arc<Session>,
    process_id: i32,
    limit: Duration,
    notice: ResponseItem,
) {
    let process = {
        let store = session
            .services
            .unified_exec_manager
            .process_store
            .lock()
            .await;
        let Some(entry) = store.processes.get(&process_id) else {
            return;
        };
        Arc::clone(&entry.process)
    };
    let session = Arc::downgrade(session);
    tokio::spawn(async move {
        let exited = process.cancellation_token();
        tokio::select! {
            () = exited.cancelled() => return,
            () = tokio::time::sleep(limit) => {}
        }
        let Some(session) = session.upgrade() else {
            return;
        };
        {
            let store = session
                .services
                .unified_exec_manager
                .process_store
                .lock()
                .await;
            // The id may have gone to another command after this one was read and removed.
            let same = store
                .processes
                .get(&process_id)
                .is_some_and(|entry| Arc::ptr_eq(&entry.process, &process));
            if !same || process.has_exited() {
                return;
            }
            process.mark_timed_out();
        }
        process.terminate();
        if !session.turn_starts_closed() {
            session.deliver_background_notice(notice).await;
        }
    });
}
