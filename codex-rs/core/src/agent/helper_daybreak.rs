// SPDX-FileCopyrightText: Copyright 2025 OpenAI
// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0
// Modified by Tianyu (Sky) Lu in 2026: share the enrolment rule between a spawn and a reopening

//! Account-bound Daybreak intent for native helpers and live goals.

pub(crate) mod goal;
pub(crate) mod turn;

use crate::codex_thread::CodexThread;
use crate::config::Config;
use crate::session::session::Session;
use crate::session::turn_context::TurnContext;
use codex_features::Feature;
use codex_login::AuthOwner;
use codex_protocol::openai_models::SavedDaybreakChoice;
use codex_thread_store::PendingDaybreakPreference;
use codex_thread_store::ThreadStoreError;
use std::sync::Arc;

/// Enrollment is local to a fresh root or a native child admitted at spawn. A closed
/// native child which its spawner reopens is admitted again by the same rule.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Enrollment {
    Root,
    NativeHelper,
}

/// Request that a speculative root opt out of the propagation experiment.
pub(crate) struct PreventRootEnrollment;

/// The saved choice and the account under which the choice was observed.
#[derive(Clone, Debug)]
pub(crate) struct SavedIntent {
    pub(crate) choice: Result<SavedDaybreakChoice, String>,
    pub(crate) owner: AuthOwner,
}

pub(crate) fn eligible_owner(session: &Session) -> Option<AuthOwner> {
    let manager = &session.services.auth_manager;
    let credential = manager
        .auth_cached()
        .filter(codex_login::CodexAuth::is_chatgpt_auth)?;
    manager.auth_owner_for(&credential)
}

/// The parent's enrollment when a native child of `parent` is enrolled: propagation is
/// enabled for the child and for the parent, and the parent is itself enrolled.
/// Spawning and reopening a child share this one admission rule.
pub(crate) async fn native_helper_enrollment(
    parent: &CodexThread,
    child_config: &Config,
) -> Option<Arc<Enrollment>> {
    if !child_config
        .features
        .enabled(Feature::DaybreakProgramPropagation)
    {
        return None;
    }
    let enrollment = parent.thread_extension_data().get::<Enrollment>()?;
    parent
        .session
        .get_config()
        .await
        .features
        .enabled(Feature::DaybreakProgramPropagation)
        .then_some(enrollment)
}

/// Whether the sending turn and the child both talk to the first-party provider, so
/// that the saved choice selects a program for the child.
pub(crate) fn propagates_program(
    spawn_owner: Option<&AuthOwner>,
    turn: &TurnContext,
    child_config: &Config,
) -> bool {
    spawn_owner.is_some()
        && turn.config.model_provider_id == codex_model_provider_info::OPENAI_PROVIDER_ID
        && codex_model_provider::provider_uses_first_party_auth_path(turn.provider.info())
        && child_config.model_provider_id == codex_model_provider_info::OPENAI_PROVIDER_ID
        && child_config
            .model_provider
            .supports_cyber_access_programs(&child_config.model_provider_id)
        && codex_model_provider::provider_uses_first_party_auth_path(&child_config.model_provider)
}

/// The enrollment of a native child whose closed thread is loaded again. A closed
/// thread keeps nothing of its enrollment, so the rule of a spawn is applied again
/// against the live parent and the turn which reopens the child.
pub(crate) struct ReopenedEnrollment {
    intent: Option<SavedIntent>,
}

impl ReopenedEnrollment {
    /// `None` when a child spawned by `parent` under `child_config` is not enrolled.
    /// A saved choice which cannot be read fails the reopening, as it fails a spawn.
    pub(crate) async fn resolve(
        parent: &CodexThread,
        parent_turn: Option<&TurnContext>,
        child_config: &Config,
    ) -> Result<Option<Self>, String> {
        let Some(enrollment) = native_helper_enrollment(parent, child_config).await else {
            return Ok(None);
        };
        let Some(turn) = parent_turn else {
            return Ok(Some(Self { intent: None }));
        };
        let spawn_owner = eligible_owner(&parent.session);
        let intent =
            match spawning_intent(&parent.session, turn, &enrollment, spawn_owner.as_ref()).await {
                Some(SavedIntent {
                    choice: Err(error), ..
                }) if propagates_program(spawn_owner.as_ref(), turn, child_config) => {
                    return Err(error);
                }
                intent => intent.filter(|intent| intent.choice.is_ok()),
            };
        Ok(Some(Self { intent }))
    }

    /// Attach the enrollment before the reopened child admits a turn. The inherited
    /// choice is bound to the parent's credential source, so a child loaded with
    /// another source stays unenrolled.
    pub(crate) fn apply(self, parent: &CodexThread, child: &CodexThread) {
        if !Arc::ptr_eq(
            &parent.session.services.auth_manager,
            &child.session.services.auth_manager,
        ) {
            return;
        }
        let data = child.thread_extension_data();
        data.insert(Enrollment::NativeHelper);
        if let Some(intent) = self.intent {
            data.insert(intent);
        }
    }
}

pub(crate) async fn spawning_intent(
    parent: &Session,
    turn: &TurnContext,
    enrollment: &Enrollment,
    spawn_owner: Option<&AuthOwner>,
) -> Option<SavedIntent> {
    let owner = spawn_owner?;
    if turn.config.model_provider_id != codex_model_provider_info::OPENAI_PROVIDER_ID
        || !codex_model_provider::provider_uses_first_party_auth_path(turn.provider.info())
    {
        return None;
    }
    if *enrollment == Enrollment::NativeHelper {
        // A nested spawn inherits the choice recorded for the sending turn, including
        // when a concrete override is forwarded independently in the spawn options.
        return turn
            .extension_data
            .get::<SavedIntent>()
            .map(|intent| intent.as_ref().clone());
    }
    let choice = match saved_choice(parent).await {
        Ok(Some(enabled)) => Ok(SavedDaybreakChoice::from(Some(enabled))),
        Ok(None) => return None,
        Err(error) => Err(error),
    };
    Some(SavedIntent {
        choice,
        owner: owner.clone(),
    })
}

pub(crate) async fn saved_choice(session: &Session) -> Result<Option<bool>, String> {
    let thread_id = session.thread_id();
    let read_error =
        |error| format!("Could not read the Daybreak preference for thread {thread_id}: {error}");
    let pending =
        PendingDaybreakPreference::read(session.services.thread_store.as_ref(), thread_id)
            .await
            .map_err(read_error)?;
    let Some(live) = session.live_thread() else {
        return Ok(None);
    };
    let stored = match live
        .read_thread(
            /*include_archived*/ false, /*include_history*/ false,
        )
        .await
    {
        Ok(thread) => thread.daybreak_enabled,
        // The live handle already selects the thread for a typed not-found response.
        Err(error)
            if matches!(error, ThreadStoreError::ThreadNotFound { .. })
                || error.is_missing_for_read(thread_id) =>
        {
            None
        }
        Err(error) => return Err(read_error(error)),
    };
    Ok(pending.resolve(stored))
}
