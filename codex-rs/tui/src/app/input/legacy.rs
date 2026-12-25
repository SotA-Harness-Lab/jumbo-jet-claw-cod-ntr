// SPDX-FileCopyrightText: Copyright 2025 OpenAI
// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0
// Modified by Tianyu (Sky) Lu in 2026: made the interface translatable; ask before quitting from the prompt while work runs

//! Finish the remaining ordered key transitions. Keys that only edit the UI are already
//! handled by the synchronous dispatcher. Only an unconsumed interrupt resumes routing.

use super::*;

impl App {
    pub(in crate::app) fn handle_key_event(
        &mut self,
        tui: &mut tui::Tui,
        app_server: &mut AppServerSession,
        key: KeyEvent,
    ) -> impl Future<Output = ()> {
        let action = self.dispatch_key_event(tui, app_server, key);
        self.finish_key_action(tui, app_server, action)
    }

    pub(in crate::app) async fn handle_shared_app_keymap_action(
        &mut self,
        tui: &mut tui::Tui,
        app_server: &mut AppServerSession,
        key: KeyEvent,
    ) -> bool {
        let Some(action) = self.dispatch_shared_key(tui, app_server, key) else {
            return false;
        };
        self.finish_key_action(tui, app_server, action).await;
        true
    }

    async fn finish_key_action(
        &mut self,
        tui: &mut tui::Tui,
        app_server: &mut AppServerSession,
        mut action: KeyAction,
    ) {
        loop {
            match action {
                KeyAction::Handled => return,
                KeyAction::Recover(thread_id) => {
                    if !self.chat_widget.is_archived_view() {
                        archived_thread::resume_displayed_thread(self, tui, app_server, thread_id)
                            .await;
                        return;
                    }
                    if let Err(error) = app_server.thread_unarchive(thread_id).await {
                        if app_server.thread_params_mode() != crate::ThreadParamsMode::Cloud
                            && crate::app_server_session::is_active_writer_error(&error)
                        {
                            archived_thread::resume_displayed_thread(
                                self, tui, app_server, thread_id,
                            )
                            .await;
                            return;
                        }
                        // Another client may have restored it before its notification arrived.
                        let already_unarchived = error.chain().any(|cause| {
                            cause.to_string().contains(&format!(
                                "no archived rollout found for thread id {thread_id}"
                            ))
                        }) && app_server
                            .thread_read(thread_id, /*include_turns*/ false)
                            .await
                            .is_ok();
                        if !already_unarchived {
                            self.chat_widget.add_error_message(tr!(
                                "Failed to unarchive thread: {error}",
                                error = format!("{error:#}")
                            ));
                            return;
                        }
                    }
                    archived_thread::resume_after_unarchive(self, tui, app_server, thread_id).await;
                }
                KeyAction::SelectAdjacent(direction) => {
                    if let Some(thread_id) = self
                        .adjacent_thread_id_with_backfill(app_server, direction)
                        .await
                    {
                        let _ = self.select_agent_thread(tui, app_server, thread_id).await;
                    }
                }
                KeyAction::Interrupt { key, activation } => {
                    if self.confirm_running_task_exit(key).await
                        || self.maybe_return_from_side(tui, app_server, key).await
                    {
                        return;
                    }
                    action = self.dispatch_composer_key(tui, app_server, key, activation);
                    continue;
                }
                KeyAction::OpenWarnings => {
                    self.verify_managed_daemon().await;
                    self.open_warnings();
                }
                KeyAction::AdvanceConversation => self.advance_conversation(tui, app_server).await,
            }
            return;
        }
    }

    async fn confirm_running_task_exit(&mut self, key_event: KeyEvent) -> bool {
        if matches!(self.app_server_target, AppServerTarget::LocalDaemon { .. })
            && self.overlay.is_none()
            && self.chat_widget.no_modal_or_popup_active()
            && self.chat_widget.composer_is_empty()
            && self.active_side_parent_thread_id().is_none()
            && matches!(
                key_event,
                KeyEvent {
                    code: KeyCode::Char(c),
                    modifiers,
                    kind: KeyEventKind::Press,
                    ..
                } if modifiers.contains(KeyModifiers::CONTROL) && c.eq_ignore_ascii_case(&'c')
            )
        {
            if self.show_running_task_exit_picker().await {
                return true;
            }
        }

        false
    }
}
