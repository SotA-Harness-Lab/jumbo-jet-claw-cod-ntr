# codex-app-server

The app server runs ccn's threads and turns for a client program (the TUI,
`ccn exec`, an SDK, an editor) and speaks JSON-RPC with it. This page is the
protocol's reference: every method, then the behaviour a client has to know,
topic by topic.

## Running

```sh
ccn app-server
```

It reads requests from stdin and writes responses and notifications to stdout,
one JSON object per line.

| Option | Effect |
| --- | --- |
| `--listen <URL>` | Transport: `stdio://` (default), `unix://` (the control socket, `$CODEX_HOME/ccn-app-server-control/app-server-control.sock`), `unix://<PATH>`, `ws://<IP>:<PORT>`, or `off`. |
| `--stdio` | Same as `--listen stdio://`. |
| `--ws-auth <MODE>` | Authentication for WebSocket connections: `capability-token` or `signed-bearer-token`. |
| `--ws-token-file <PATH>`, `--ws-token-sha256 <HEX>` | The capability token, as a file or as the SHA-256 digest of the token. |
| `--ws-shared-secret-file <PATH>`, `--ws-issuer <ISSUER>`, `--ws-audience <AUDIENCE>`, `--ws-max-clock-skew-seconds <SECONDS>` | Validation of signed JWT bearer tokens. |
| `--code-mode-host <URL>` | Connect to a remote code-mode host instead of starting a local one. |
| `--strict-config` | Fail when `config.toml` has fields this version does not know. |
| `--analytics-default-enabled` | Turn analytics on unless `[analytics] enabled = false` is in `config.toml`. |
| `--cloud-skills-snapshot <PATH>` | Load cloud skills from a JSON snapshot instead of a live skill service. |
| `--print-startup-config`, `--startup-oauth` | [Configuration server sign-in during startup](#configuration-server-sign-in-during-startup). |

WebSocket and Unix socket clients send one message per WebSocket text frame. A
`ws://` address that is not loopback needs `--ws-auth`. The `ws://` listener
refuses a request with an `Origin` header, and answers `GET /readyz` and
`GET /healthz` with 200.

`ccn app-server proxy [--sock <SOCKET_PATH>]` copies the bytes of stdio to and
from a running server's control socket. `ccn app-server daemon` manages a
background server ([codex-app-server-daemon](../app-server-daemon/README.md)).

## Messages

Messages are JSON-RPC 2.0 without the `"jsonrpc": "2.0"` field: a request has
`id`, `method` and `params`, a response `id` and `result` or `error`, a
notification `method` and `params`.

A connection starts with one `initialize` request, then the client's
`initialized` notification. Any other request before it fails with
`Not initialized`, and a second `initialize` with `Already initialized`.

```json
{ "id": 0, "method": "initialize", "params": {
    "clientInfo": { "name": "<CLIENT_NAME>", "title": null, "version": "<CLIENT_VERSION>" },
    "capabilities": { "experimentalApi": true }
} }
{ "id": 0, "result": { "userAgent": "...", "codexHome": "...", "platformFamily": "unix", "platformOs": "linux" } }
{ "method": "initialized" }
```

| Capability | Effect |
| --- | --- |
| `experimentalApi` | Allows the methods and fields marked experimental. Without it they fail with `<method> requires experimentalApi capability`. |
| `optOutNotificationMethods` | Exact notification method names this connection does not want. |
| `requiredHumanApproval` | The client can show `humanCommand` approvals ([Managed human command checkpoints](#managed-human-command-checkpoints)). |
| `explicitGatewayOauth` | Gateway sign-in starts only on request ([Gateway OAuth sign-in](#gateway-oauth-sign-in)). |
| `requestAttestation` | The client answers `attestation/generate` requests. |
| `extensions` | MCP extension settings the client declares. |

| Error code | Meaning |
| --- | --- |
| `-32600` | Invalid request, an unknown method included. |
| `-32601` | The method is not available on this server or for this thread. |
| `-32602` | Invalid params. |
| `-32603` | Internal error. |
| `-32001` | Server overloaded. |

### A turn

`thread/start` (or `thread/resume` with a saved `threadId`) loads a thread and
subscribes the connection to it. `turn/start` sends the user's input:

```json
{ "id": 1, "method": "thread/start", "params": { "cwd": "<DIR>" } }
{ "id": 1, "result": { "thread": { "id": "<THREAD_ID>", ... }, ... } }
{ "id": 2, "method": "turn/start", "params": {
    "threadId": "<THREAD_ID>",
    "input": [{ "type": "text", "text": "List the tracked files." }]
} }
{ "id": 2, "result": { "turn": { "id": "<TURN_ID>", ... } } }
{ "method": "item/agentMessage/delta", "params": { "threadId": "<THREAD_ID>", "turnId": "<TURN_ID>", "itemId": "...", "delta": "..." } }
{ "method": "turn/completed", "params": { "threadId": "<THREAD_ID>", "turn": { "id": "<TURN_ID>", "status": "completed", ... } } }
```

Each step of the turn (a message, a command, a file change) is an item, between
`item/started` and `item/completed`. The turn ends with `turn/completed`, whose
`turn.status` is `completed`, `interrupted` or `failed`.

While it runs, the server may ask for an approval, for example with
`item/commandExecution/requestApproval`; answer `{"decision": "accept"}`,
`"decline"` (the turn goes on) or `"cancel"` (the turn stops). `turn/steer` adds
input to the running turn, `turn/interrupt` stops it.

## Types

The types named in the tables below are defined in
`../app-server-protocol/src/protocol/` (`v2/`, and `v1.rs` for `initialize`
and the methods not meant for new clients). To get them as files:

```sh
ccn app-server generate-ts --out <DIR> [--prettier <PRETTIER_BIN>] [--experimental]
ccn app-server generate-json-schema --out <DIR> [--experimental]
```

## Methods

The three tables are printed from the protocol's definitions:
`python3 app-server-protocol/scripts/readme_method_tables.py <requests|server-requests|notifications>`.

### Client requests

| Method | Params | Result |
| --- | --- | --- |
| `account/bedrock/checkGovCloudRequirements` (experimental) | `BedrockCheckGovCloudRequirementsParams` | `BedrockCheckGovCloudRequirementsResponse` |
| `account/bedrock/discover` (experimental) | `BedrockDiscoverParams` | `BedrockDiscoverResponse` |
| `account/bedrock/setup` (experimental) | `BedrockSetupParams` | `BedrockSetupResponse` |
| `account/gatewayOAuth/cancel` | none | `GatewayOAuthCancelResponse` |
| `account/gatewayOAuth/login` | `NullableGatewayOAuthLoginParams` | `GatewayOAuthLoginResponse` |
| `account/gatewayOAuth/read` | `NullableGatewayOAuthReadParams` | `GatewayOAuthReadResponse` |
| `account/gcp/setup` (experimental) | `GcpSetupParams` | `GcpSetupResponse` |
| `account/login/cancel` | `CancelLoginAccountParams` | `CancelLoginAccountResponse` |
| `account/login/start` | `LoginAccountParams` | `LoginAccountResponse` |
| `account/logout` | none | `LogoutAccountResponse` |
| `account/rateLimitResetCredit/consume` | `ConsumeAccountRateLimitResetCreditParams` | `ConsumeAccountRateLimitResetCreditResponse` |
| `account/rateLimits/read` | `NullableGetAccountRateLimitsParams` | `GetAccountRateLimitsResponse` |
| `account/read` | `GetAccountParams` | `GetAccountResponse` |
| `account/securitySetup/read` | none | `GetAccountSecuritySetupResponse` |
| `account/sendAddCreditsNudgeEmail` | `SendAddCreditsNudgeEmailParams` | `SendAddCreditsNudgeEmailResponse` |
| `account/usage/read` | `NullableGetAccountTokenUsageParams` | `GetAccountTokenUsageResponse` |
| `account/voiceSettings/read` (experimental) | `NullableAccountVoiceSettingsReadParams` | `AccountVoiceSettingsReadResponse` |
| `account/voiceSettings/write` (experimental) | `AccountVoiceSettingsWriteParams` | `AccountVoiceSettingsWriteResponse` |
| `account/workspaceMessages/read` | none | `GetWorkspaceMessagesResponse` |
| `accountSession/list` (experimental) | `AccountSessionsListParams` | `AccountSessionsResponse` |
| `accountSession/switch` (experimental) | `AccountSessionsSwitchParams` | `AccountSessionsSwitchResponse` |
| `app/installed` | `AppsInstalledParams` | `AppsInstalledResponse` |
| `app/list` | `AppsListParams` | `AppsListResponse` |
| `app/read` | `AppsReadParams` | `AppsReadResponse` |
| `collaborationMode/list` (experimental) | `CollaborationModeListParams` | `CollaborationModeListResponse` |
| `command/exec` | `CommandExecParams` | `CommandExecResponse` |
| `command/exec/resize` | `CommandExecResizeParams` | `CommandExecResizeResponse` |
| `command/exec/terminate` | `CommandExecTerminateParams` | `CommandExecTerminateResponse` |
| `command/exec/write` | `CommandExecWriteParams` | `CommandExecWriteResponse` |
| `config/batchWrite` | `ConfigBatchWriteParams` | `ConfigWriteResponse` |
| `config/mcpServer/reload` | none | `McpServerRefreshResponse` |
| `config/read` | `ConfigReadParams` | `ConfigReadResponse` |
| `config/value/write` | `ConfigValueWriteParams` | `ConfigWriteResponse` |
| `configRequirements/read` | none | `ConfigRequirementsReadResponse` |
| `environment/add` (experimental) | `EnvironmentAddParams` | `EnvironmentAddResponse` |
| `environment/info` (experimental) | `EnvironmentInfoParams` | `EnvironmentInfoResponse` |
| `environment/status` (experimental) | `EnvironmentStatusParams` | `EnvironmentStatusResponse` |
| `experimentalFeature/enablement/set` | `ExperimentalFeatureEnablementSetParams` | `ExperimentalFeatureEnablementSetResponse` |
| `experimentalFeature/list` | `ExperimentalFeatureListParams` | `ExperimentalFeatureListResponse` |
| `externalAgentConfig/detect` | `ExternalAgentConfigDetectParams` | `ExternalAgentConfigDetectResponse` |
| `externalAgentConfig/import` | `ExternalAgentConfigImportParams` | `ExternalAgentConfigImportResponse` |
| `externalAgentConfig/import/readHistories` | none | `ExternalAgentConfigImportHistoriesReadResponse` |
| `externalAgentConfig/import/recordHistory` | `ExternalAgentConfigImportHistoryRecordParams` | `ExternalAgentConfigImportHistoryRecordResponse` |
| `feedback/save` | `FeedbackSaveParams` | `FeedbackSaveResponse` |
| `feedback/upload` | `FeedbackUploadParams` | `FeedbackUploadResponse` |
| `fs/copy` | `FsCopyParams` | `FsCopyResponse` |
| `fs/createDirectory` | `FsCreateDirectoryParams` | `FsCreateDirectoryResponse` |
| `fs/createUniqueDirectory` (experimental) | `FsCreateUniqueDirectoryParams` | `FsCreateUniqueDirectoryResponse` |
| `fs/getMetadata` | `FsGetMetadataParams` | `FsGetMetadataResponse` |
| `fs/readDirectory` | `FsReadDirectoryParams` | `FsReadDirectoryResponse` |
| `fs/readFile` | `FsReadFileParams` | `FsReadFileResponse` |
| `fs/remove` | `FsRemoveParams` | `FsRemoveResponse` |
| `fs/unwatch` | `FsUnwatchParams` | `FsUnwatchResponse` |
| `fs/watch` | `FsWatchParams` | `FsWatchResponse` |
| `fs/writeFile` | `FsWriteFileParams` | `FsWriteFileResponse` |
| `fuzzyFileSearch` | `FuzzyFileSearchParams` | `FuzzyFileSearchResponse` |
| `fuzzyFileSearch/sessionStart` (experimental) | `FuzzyFileSearchSessionStartParams` | `FuzzyFileSearchSessionStartResponse` |
| `fuzzyFileSearch/sessionStop` (experimental) | `FuzzyFileSearchSessionStopParams` | `FuzzyFileSearchSessionStopResponse` |
| `fuzzyFileSearch/sessionUpdate` (experimental) | `FuzzyFileSearchSessionUpdateParams` | `FuzzyFileSearchSessionUpdateResponse` |
| `getAuthStatus` | `GetAuthStatusParams` | `GetAuthStatusResponse` |
| `getConversationSummary` | `GetConversationSummaryParams` | `GetConversationSummaryResponse` |
| `gitDiffToRemote` | `GitDiffToRemoteParams` | `GitDiffToRemoteResponse` |
| `hooks/list` | `HooksListParams` | `HooksListResponse` |
| `initialize` | `InitializeParams` | `InitializeResponse` |
| `marketplace/add` | `MarketplaceAddParams` | `MarketplaceAddResponse` |
| `marketplace/remove` | `MarketplaceRemoveParams` | `MarketplaceRemoveResponse` |
| `marketplace/upgrade` | `MarketplaceUpgradeParams` | `MarketplaceUpgradeResponse` |
| `mcpServer/event/stream/start` (experimental) | `McpServerEventStreamStartParams` | `McpServerEventStreamStartResponse` |
| `mcpServer/event/stream/stop` (experimental) | `McpServerEventStreamStopParams` | `McpServerEventStreamStopResponse` |
| `mcpServer/oauth/login` | `McpServerOauthLoginParams` | `McpServerOauthLoginResponse` |
| `mcpServer/resource/read` | `McpResourceReadParams` | `McpResourceReadResponse` |
| `mcpServer/tool/call` | `McpServerToolCallParams` | `McpServerToolCallResponse` |
| `mcpServerStatus/list` | `ListMcpServerStatusParams` | `ListMcpServerStatusResponse` |
| `memory/reset` (experimental) | none | `MemoryResetResponse` |
| `memory/status` (experimental) | `MemoryStatusParams` | `MemoryStatusResponse` |
| `model/list` | `ModelListParams` | `ModelListResponse` |
| `modelProvider/capabilities/read` | `ModelProviderCapabilitiesReadParams` | `ModelProviderCapabilitiesReadResponse` |
| `modelProvider/config/write` | `ModelProviderConfigWriteParams` | `ModelProviderConfigWriteResponse` |
| `modelProvider/default/set` | `ModelProviderDefaultSetParams` | `ConfigWriteResponse` |
| `modelProvider/list` | `ModelProviderListParams` | `ModelProviderListResponse` |
| `permissionProfile/list` | `PermissionProfileListParams` | `PermissionProfileListResponse` |
| `plugin/install` | `PluginInstallParams` | `PluginInstallResponse` |
| `plugin/installed` | `PluginInstalledParams` | `PluginInstalledResponse` |
| `plugin/list` | `PluginListParams` | `PluginListResponse` |
| `plugin/read` | `PluginReadParams` | `PluginReadResponse` |
| `plugin/reconcile` | `PluginReconcileParams` | `PluginReconcileResponse` |
| `plugin/search` (experimental) | `PluginSearchParams` | `PluginSearchResponse` |
| `plugin/share/checkout` | `PluginShareCheckoutParams` | `PluginShareCheckoutResponse` |
| `plugin/share/delete` | `PluginShareDeleteParams` | `PluginShareDeleteResponse` |
| `plugin/share/list` | `PluginShareListParams` | `PluginShareListResponse` |
| `plugin/share/save` | `PluginShareSaveParams` | `PluginShareSaveResponse` |
| `plugin/share/updateTargets` | `PluginShareUpdateTargetsParams` | `PluginShareUpdateTargetsResponse` |
| `plugin/skill/read` | `PluginSkillReadParams` | `PluginSkillReadResponse` |
| `plugin/uninstall` | `PluginUninstallParams` | `PluginUninstallResponse` |
| `process/kill` (experimental) | `ProcessKillParams` | `ProcessKillResponse` |
| `process/resizePty` (experimental) | `ProcessResizePtyParams` | `ProcessResizePtyResponse` |
| `process/spawn` (experimental) | `ProcessSpawnParams` | `ProcessSpawnResponse` |
| `process/writeStdin` (experimental) | `ProcessWriteStdinParams` | `ProcessWriteStdinResponse` |
| `project/create` (experimental) | `ProjectCreateParams` | `ProjectCreateResponse` |
| `project/delete` (experimental) | `ProjectDeleteParams` | `ProjectDeleteResponse` |
| `project/import` (experimental) | `ProjectImportParams` | `ProjectImportResponse` |
| `project/list` (experimental) | `ProjectListParams` | `ProjectListResponse` |
| `project/move` (experimental) | `ProjectMoveParams` | `ProjectMoveResponse` |
| `project/read` (experimental) | `ProjectReadParams` | `ProjectReadResponse` |
| `project/update` (experimental) | `ProjectUpdateParams` | `ProjectUpdateResponse` |
| `remoteControl/client/list` (experimental) | `RemoteControlClientsListParams` | `RemoteControlClientsListResponse` |
| `remoteControl/client/revoke` (experimental) | `RemoteControlClientsRevokeParams` | `RemoteControlClientsRevokeResponse` |
| `remoteControl/disable` (experimental) | `NullableRemoteControlDisableParams` | `RemoteControlDisableResponse` |
| `remoteControl/enable` (experimental) | `NullableRemoteControlEnableParams` | `RemoteControlEnableResponse` |
| `remoteControl/pairing/start` (experimental) | `RemoteControlPairingStartParams` | `RemoteControlPairingStartResponse` |
| `remoteControl/pairing/status` (experimental) | `RemoteControlPairingStatusParams` | `RemoteControlPairingStatusResponse` |
| `remoteControl/status/read` (experimental) | none | `RemoteControlStatusReadResponse` |
| `review/start` | `ReviewStartParams` | `ReviewStartResponse` |
| `rollout/compress` (experimental) | none | `RolloutCompressResponse` |
| `server/diagnostics` (experimental) | `ServerDiagnosticsParams` | `ServerDiagnosticsResponse` |
| `skills/config/write` | `SkillsConfigWriteParams` | `SkillsConfigWriteResponse` |
| `skills/extraRoots/set` | `SkillsExtraRootsSetParams` | `SkillsExtraRootsSetResponse` |
| `skills/list` | `SkillsListParams` | `SkillsListResponse` |
| `thread/approveGuardianDeniedAction` | `ThreadApproveGuardianDeniedActionParams` | `ThreadApproveGuardianDeniedActionResponse` |
| `thread/archive` | `ThreadArchiveParams` | `ThreadArchiveResponse` |
| `thread/attachment/add` | `ThreadAttachmentAddParams` | `ThreadAttachmentAddResponse` |
| `thread/attachment/list` | `ThreadAttachmentListParams` | `ThreadAttachmentListResponse` |
| `thread/attachment/remove` | `ThreadAttachmentRemoveParams` | `ThreadAttachmentRemoveResponse` |
| `thread/attachmentOwner/list` | `ThreadAttachmentOwnerListParams` | `ThreadAttachmentOwnerListResponse` |
| `thread/backgroundTerminals/clean` (experimental) | `ThreadBackgroundTerminalsCleanParams` | `ThreadBackgroundTerminalsCleanResponse` |
| `thread/backgroundTerminals/list` (experimental) | `ThreadBackgroundTerminalsListParams` | `ThreadBackgroundTerminalsListResponse` |
| `thread/backgroundTerminals/terminate` (experimental) | `ThreadBackgroundTerminalsTerminateParams` | `ThreadBackgroundTerminalsTerminateResponse` |
| `thread/compact/start` | `ThreadCompactStartParams` | `ThreadCompactStartResponse` |
| `thread/decrement_elicitation` (experimental) | `ThreadDecrementElicitationParams` | `ThreadDecrementElicitationResponse` |
| `thread/delete` | `ThreadDeleteParams` | `ThreadDeleteResponse` |
| `thread/environment/attach` (experimental) | `ThreadEnvironmentAttachParams` | `ThreadEnvironmentAttachResponse` |
| `thread/fork` | `ThreadForkParams` | `ThreadForkResponse` |
| `thread/goal/clear` | `ThreadGoalClearParams` | `ThreadGoalClearResponse` |
| `thread/goal/get` | `ThreadGoalGetParams` | `ThreadGoalGetResponse` |
| `thread/goal/set` | `ThreadGoalSetParams` | `ThreadGoalSetResponse` |
| `thread/guardianReview` (experimental) | `ThreadGuardianReviewParams` | `ThreadGuardianReviewResponse` |
| `thread/increment_elicitation` (experimental) | `ThreadIncrementElicitationParams` | `ThreadIncrementElicitationResponse` |
| `thread/inject_items` | `ThreadInjectItemsParams` | `ThreadInjectItemsResponse` |
| `thread/items/list` | `ThreadItemsListParams` | `ThreadItemsListResponse` |
| `thread/items/read` (experimental) | `ThreadItemsReadParams` | `ThreadItemsReadResponse` |
| `thread/list` | `ThreadListParams` | `ThreadListResponse` |
| `thread/loaded/list` | `ThreadLoadedListParams` | `ThreadLoadedListResponse` |
| `thread/memory/read` (experimental) | `ThreadMemoryReadParams` | `ThreadMemoryReadResponse` |
| `thread/memoryMode/set` (experimental) | `ThreadMemoryModeSetParams` | `ThreadMemoryModeSetResponse` |
| `thread/metadata/list` (experimental) | `ThreadMetadataListParams` | `ThreadMetadataListResponse` |
| `thread/metadata/update` | `ThreadMetadataUpdateParams` | `ThreadMetadataUpdateResponse` |
| `thread/name/set` | `ThreadSetNameParams` | `ThreadSetNameResponse` |
| `thread/prediction/request` (experimental) | `ThreadPredictionRequestParams` | `ThreadPredictionRequestResponse` |
| `thread/prepareApprovedPlan` (experimental) | `ThreadPrepareApprovedPlanParams` | `ThreadPrepareApprovedPlanResponse` |
| `thread/queue/add` (experimental) | `ThreadQueueAddParams` | `ThreadQueueAddResponse` |
| `thread/queue/delete` (experimental) | `ThreadQueueDeleteParams` | `ThreadQueueDeleteResponse` |
| `thread/queue/list` (experimental) | `ThreadQueueListParams` | `ThreadQueueListResponse` |
| `thread/queue/reorder` (experimental) | `ThreadQueueReorderParams` | `ThreadQueueReorderResponse` |
| `thread/queue/start` (experimental) | `ThreadQueueStartParams` | `ThreadQueueStartResponse` |
| `thread/queue/update` (experimental) | `ThreadQueueUpdateParams` | `ThreadQueueUpdateResponse` |
| `thread/read` | `ThreadReadParams` | `ThreadReadResponse` |
| `thread/readState/update` (experimental) | `ThreadReadStateUpdateParams` | `ThreadReadStateUpdateResponse` |
| `thread/realtime/appendAudio` (experimental) | `ThreadRealtimeAppendAudioParams` | `ThreadRealtimeAppendAudioResponse` |
| `thread/realtime/appendSpeech` (experimental) | `ThreadRealtimeAppendSpeechParams` | `ThreadRealtimeAppendSpeechResponse` |
| `thread/realtime/appendText` (experimental) | `ThreadRealtimeAppendTextParams` | `ThreadRealtimeAppendTextResponse` |
| `thread/realtime/list` (experimental) | `ThreadRealtimeListParams` | `ThreadRealtimeListResponse` |
| `thread/realtime/listVoices` (experimental) | `ThreadRealtimeListVoicesParams` | `ThreadRealtimeListVoicesResponse` |
| `thread/realtime/start` (experimental) | `ThreadRealtimeStartParams` | `ThreadRealtimeStartResponse` |
| `thread/realtime/stop` (experimental) | `ThreadRealtimeStopParams` | `ThreadRealtimeStopResponse` |
| `thread/resume` | `ThreadResumeParams` | `ThreadResumeResponse` |
| `thread/revert` | `ThreadRevertParams` | `ThreadRevertResponse` |
| `thread/sample` (experimental) | `ThreadSampleParams` | `ThreadSampleResponse` |
| `thread/sample/cancel` (experimental) | `ThreadSampleCancelParams` | `ThreadSampleCancelResponse` |
| `thread/search` (experimental) | `ThreadSearchParams` | `ThreadSearchResponse` |
| `thread/search/cancel` (experimental) | `ThreadSearchCancelParams` | `ThreadSearchCancelResponse` |
| `thread/search/stream` (experimental) | `ThreadSearchParams` | `ThreadSearchResponse` |
| `thread/search/stream/cancel` (experimental) | `ThreadSearchCancelParams` | `ThreadSearchCancelResponse` |
| `thread/searchOccurrences` (experimental) | `ThreadSearchOccurrencesParams` | `ThreadSearchOccurrencesResponse` |
| `thread/section/move` | `ThreadSectionMoveParams` | `ThreadSectionMoveResponse` |
| `thread/settings/update` (experimental) | `ThreadSettingsUpdateParams` | `ThreadSettingsUpdateResponse` |
| `thread/shellCommand` | `ThreadShellCommandParams` | `ThreadShellCommandResponse` |
| `thread/start` | `ThreadStartParams` | `ThreadStartResponse` |
| `thread/timeline/list` (experimental) | `ThreadTimelineListParams` | `ThreadTimelineListResponse` |
| `thread/turns/list` | `ThreadTurnsListParams` | `ThreadTurnsListResponse` |
| `thread/unarchive` | `ThreadUnarchiveParams` | `ThreadUnarchiveResponse` |
| `thread/unsubscribe` | `ThreadUnsubscribeParams` | `ThreadUnsubscribeResponse` |
| `threadSection/create` | `ThreadSectionCreateParams` | `ThreadSectionCreateResponse` |
| `threadSection/delete` | `ThreadSectionDeleteParams` | `ThreadSectionDeleteResponse` |
| `threadSection/list` | `ThreadSectionListParams` | `ThreadSectionListResponse` |
| `threadSection/update` | `ThreadSectionUpdateParams` | `ThreadSectionUpdateResponse` |
| `turn/interrupt` | `TurnInterruptParams` | `TurnInterruptResponse` |
| `turn/settings/update` (experimental) | `TurnSettingsUpdateParams` | `TurnSettingsUpdateResponse` |
| `turn/start` | `TurnStartParams` | `TurnStartResponse` |
| `turn/steer` | `TurnSteerParams` | `TurnSteerResponse` |
| `userVerification/cancel` (experimental) | `UserVerificationCancelParams` | `UserVerificationCancelResponse` |
| `userVerification/delete` (experimental) | `UserVerificationDeleteParams` | `UserVerificationDeleteResponse` |
| `userVerification/enroll` (experimental) | `UserVerificationEnrollParams` | `UserVerificationEnrollResponse` |
| `userVerification/status` (experimental) | `UserVerificationStatusParams` | `UserVerificationStatusResponse` |
| `userVerification/verify` (experimental) | `UserVerificationVerifyParams` | `UserVerificationVerifyResponse` |
| `windowsSandbox/readiness` | none | `WindowsSandboxReadinessResponse` |
| `windowsSandbox/setupStart` | `WindowsSandboxSetupStartParams` | `WindowsSandboxSetupStartResponse` |

`getConversationSummary`, `gitDiffToRemote` and `getAuthStatus` are not meant
for new clients: read threads with `thread/read` and the account with
`account/read`.

### Server requests

The server sends these to the client, which answers with the result.

| Method | Params | Result |
| --- | --- | --- |
| `item/commandExecution/requestApproval` | `CommandExecutionRequestApprovalParams` | `CommandExecutionRequestApprovalResponse` |
| `item/fileChange/requestApproval` | `FileChangeRequestApprovalParams` | `FileChangeRequestApprovalResponse` |
| `item/tool/requestUserInput` | `ToolRequestUserInputParams` | `ToolRequestUserInputResponse` |
| `mcpServer/elicitation/request` | `McpServerElicitationRequestParams` | `McpServerElicitationRequestResponse` |
| `item/permissions/requestApproval` | `PermissionsRequestApprovalParams` | `PermissionsRequestApprovalResponse` |
| `item/tool/call` | `DynamicToolCallParams` | `DynamicToolCallResult` |
| `account/chatgptAuthTokens/refresh` | `ChatgptAuthTokensRefreshParams` | `ChatgptAuthTokensRefreshResponse` |
| `attestation/generate` | `AttestationGenerateParams` | `AttestationGenerateResponse` |
| `applyPatchApproval` | `ApplyPatchApprovalParams` | `ApplyPatchApprovalResponse` |
| `execCommandApproval` | `ExecCommandApprovalParams` | `ExecCommandApprovalResponse` |

`applyPatchApproval` and `execCommandApproval` are defined but not sent: handle
the `item/...` requests.

### Server notifications

| Method | Params |
| --- | --- |
| `account/gatewayOAuth/changed` | `GatewayOAuthChangedNotification` |
| `account/login/completed` | `AccountLoginCompletedNotification` |
| `account/rateLimits/updated` | `AccountRateLimitsUpdatedNotification` |
| `account/updated` | `AccountUpdatedNotification` |
| `app/list/updated` | `AppListUpdatedNotification` |
| `autoApprovalReview/strictReviewRequired` (experimental) | `StrictReviewRequiredNotification` |
| `command/exec/outputDelta` | `CommandExecOutputDeltaNotification` |
| `configWarning` | `ConfigWarningNotification` |
| `deprecationNotice` | `DeprecationNoticeNotification` |
| `error` | `ErrorNotification` |
| `externalAgentConfig/import/completed` | `ExternalAgentConfigImportCompletedNotification` |
| `externalAgentConfig/import/progress` | `ExternalAgentConfigImportProgressNotification` |
| `fs/changed` | `FsChangedNotification` |
| `fuzzyFileSearch/sessionCompleted` | `FuzzyFileSearchSessionCompletedNotification` |
| `fuzzyFileSearch/sessionUpdated` | `FuzzyFileSearchSessionUpdatedNotification` |
| `guardianWarning` | `GuardianWarningNotification` |
| `hook/completed` | `HookCompletedNotification` |
| `hook/started` | `HookStartedNotification` |
| `item/agentMessage/delta` | `AgentMessageDeltaNotification` |
| `item/autoApprovalReview/completed` | `ItemGuardianApprovalReviewCompletedNotification` |
| `item/autoApprovalReview/started` | `ItemGuardianApprovalReviewStartedNotification` |
| `item/commandExecution/outputDelta` | `CommandExecutionOutputDeltaNotification` |
| `item/commandExecution/terminalInteraction` | `TerminalInteractionNotification` |
| `item/completed` | `ItemCompletedNotification` |
| `item/fileChange/outputDelta` | `FileChangeOutputDeltaNotification` |
| `item/fileChange/patchUpdated` | `FileChangePatchUpdatedNotification` |
| `item/mcpToolCall/progress` | `McpToolCallProgressNotification` |
| `item/plan/delta` | `PlanDeltaNotification` |
| `item/reasoning/summaryPartAdded` | `ReasoningSummaryPartAddedNotification` |
| `item/reasoning/summaryTextDelta` | `ReasoningSummaryTextDeltaNotification` |
| `item/reasoning/textDelta` | `ReasoningTextDeltaNotification` |
| `item/started` | `ItemStartedNotification` |
| `mcpServer/event/stream/notification` (experimental) | `McpServerEventStreamNotification` |
| `mcpServer/oauthLogin/completed` | `McpServerOauthLoginCompletedNotification` |
| `mcpServer/startupStatus/updated` | `McpServerStatusUpdatedNotification` |
| `model/rerouted` | `ModelReroutedNotification` |
| `model/safetyBuffering/updated` | `ModelSafetyBufferingUpdatedNotification` |
| `model/verification` | `ModelVerificationNotification` |
| `modelProvider/authRecoveryCompleted` | `AuthRecoveryNotification` |
| `modelProvider/authRecoveryStarted` | `AuthRecoveryNotification` |
| `process/exited` (experimental) | `ProcessExitedNotification` |
| `process/outputDelta` (experimental) | `ProcessOutputDeltaNotification` |
| `project/changed` (experimental) | `ProjectChangedNotification` |
| `rawResponse/completed` | `RawResponseCompletedNotification` |
| `rawResponseItem/completed` | `RawResponseItemCompletedNotification` |
| `remoteControl/status/changed` | `RemoteControlStatusChangedNotification` |
| `serverRequest/resolved` | `ServerRequestResolvedNotification` |
| `skills/changed` | `SkillsChangedNotification` |
| `thread/archived` | `ThreadArchivedNotification` |
| `thread/attachment/updated` | `ThreadAttachmentUpdatedNotification` |
| `thread/closed` | `ThreadClosedNotification` |
| `thread/compacted` | `ContextCompactedNotification` |
| `thread/deleted` | `ThreadDeletedNotification` |
| `thread/environment/connected` (experimental) | `EnvironmentConnectionNotification` |
| `thread/environment/disconnected` (experimental) | `EnvironmentConnectionNotification` |
| `thread/goal/cleared` | `ThreadGoalClearedNotification` |
| `thread/goal/updated` | `ThreadGoalUpdatedNotification` |
| `thread/name/updated` | `ThreadNameUpdatedNotification` |
| `thread/prediction/updated` (experimental) | `ThreadPredictionUpdatedNotification` |
| `thread/project/updated` (experimental) | `ThreadProjectUpdatedNotification` |
| `thread/queue/changed` (experimental) | `ThreadQueueChangedNotification` |
| `thread/readState/changed` (experimental) | `ThreadReadStateChangedNotification` |
| `thread/realtime/closed` (experimental) | `ThreadRealtimeClosedNotification` |
| `thread/realtime/error` (experimental) | `ThreadRealtimeErrorNotification` |
| `thread/realtime/item/completed` (experimental) | `ThreadRealtimeItemCompletedNotification` |
| `thread/realtime/item/started` (experimental) | `ThreadRealtimeItemStartedNotification` |
| `thread/realtime/item/transcript/delta` (experimental) | `ThreadRealtimeItemTranscriptDeltaNotification` |
| `thread/realtime/itemAdded` (experimental) | `ThreadRealtimeItemAddedNotification` |
| `thread/realtime/outputAudio/delta` (experimental) | `ThreadRealtimeOutputAudioDeltaNotification` |
| `thread/realtime/sdp` (experimental) | `ThreadRealtimeSdpNotification` |
| `thread/realtime/started` (experimental) | `ThreadRealtimeStartedNotification` |
| `thread/realtime/transcript/delta` (experimental) | `ThreadRealtimeTranscriptDeltaNotification` |
| `thread/realtime/transcript/done` (experimental) | `ThreadRealtimeTranscriptDoneNotification` |
| `thread/reverted` | `ThreadRevertedNotification` |
| `thread/sample/textDelta` (experimental) | `ThreadSampleTextDeltaNotification` |
| `thread/search/partial` (experimental) | `ThreadSearchPartialNotification` |
| `thread/section/changed` | `ThreadSectionChangedNotification` |
| `thread/settings/updated` (experimental) | `ThreadSettingsUpdatedNotification` |
| `thread/started` | `ThreadStartedNotification` |
| `thread/status/changed` | `ThreadStatusChangedNotification` |
| `thread/tokenUsage/updated` | `ThreadTokenUsageUpdatedNotification` |
| `thread/unarchived` | `ThreadUnarchivedNotification` |
| `turn/completed` | `TurnCompletedNotification` |
| `turn/diff/updated` | `TurnDiffUpdatedNotification` |
| `turn/moderationMetadata` (experimental) | `TurnModerationMetadataNotification` |
| `turn/plan/updated` | `TurnPlanUpdatedNotification` |
| `turn/started` | `TurnStartedNotification` |
| `warning` | `WarningNotification` |
| `windows/worldWritableWarning` | `WindowsWorldWritableWarningNotification` |
| `windowsSandbox/setupCompleted` | `WindowsSandboxSetupCompletedNotification` |

Defined but not sent: `item/fileChange/outputDelta` (use
`item/fileChange/patchUpdated`), `thread/compacted` (use the
`contextCompaction` item), `windows/worldWritableWarning` and
`thread/prediction/updated`, whose request `thread/prediction/request` fails
with `-32601`.
`rawResponseItem/completed` and `rawResponse/completed` are internal.

## Managed human command checkpoints

A managed `requirements.toml` prefix rule with `decision = "prompt-user"` makes
a matching command wait for a fresh human decision before it runs, also when
automatic review is on. Session and persistent approvals do not satisfy it.

Clients that can show the prompt initialize with `experimentalApi: true` and
`requiredHumanApproval: true`. The server sends
`item/commandExecution/requestApproval` with `kind: "humanCommand"`, a unique
`approvalId` and the command to display; the valid answers are `accept`,
`decline` and `cancel`. A pending prompt is replayed when a capable client
reconnects. With no capable connection, the command is rejected.

## Unique directory creation (experimental)

`fs/createUniqueDirectory` creates missing ancestors, claims a fresh directory
at a preferred absolute `path`, and optionally creates immediate children.

```json
{
  "path": "/srv/runs/batch/report",
  "resolveSymlinksThrough": "/srv/runs",
  "subdirectories": ["data", "logs"]
}
```

The server tries `report`, then `report-2` to `report-100`, then up to five
UUID suffixes. The preferred name is at most 218 UTF-8 bytes.

Symlinks are not followed, except through `resolveSymlinksThrough`, an absolute
ancestor of `path` (the ancestor itself may be a symlink). `..` in either input
is rejected.

`subdirectories` takes up to 16 distinct names of up to 255 bytes. The result
has the allocated `path` and `subdirectoriesCreated`, which is false when a
child failed; the directory and the children already made stay. A retry after
a lost response can create a second directory.

## Thread memory summary (experimental)

`thread/memory/read` takes `{threadId}` of a loaded thread and returns
`{summary}`, from the memory version that thread resolves to. `summary` is
`null` when memory is off or the summary is missing, unreadable or blank.

## Thread metadata pages (experimental)

`thread/turns/list` with `itemsView: "summary"` returns compact facts for the
completed turns of a thread with local paginated history. Each turn's
`metadata` has `data` (up to 16 records) and `nextCursor`. An empty `data`
with a null cursor means the turn has no facts; a null `metadata` means the
client needs the turn's items.

Each record has `turnId`, a nullable `sourceItemId`, `firstSeenOrdinal` and a
typed `record`; `thread/items/read` with the source item ID gives the details.

`thread/metadata/list` with `threadId` pages through the records from the
newest turn to the oldest, in source order within a turn. `turnId` limits it
to one turn; to continue a turn's embedded page, pass its `nextCursor` as
`cursor`.

A response has `data`, `nextCursor` and `unavailableTurnIds` (turns whose
items the client has to read, active turns included). A page scans up to 16
turns and returns up to `limit` records (default and maximum 128), so follow
`nextCursor` even after an empty page. A thread without paginated history
returns an unsupported-operation error.

## Local history by account

`currentAccountOnly: true` on `thread/list` or `thread/search` limits the
result to threads created under the current ChatGPT login. Threads without
recorded creator IDs stay visible under every account, API-key logins see all
local history, and a thread can always be opened by its ID.

## Streaming thread search (experimental)

`thread/search/stream` takes the params of `thread/search` (search term up to
65,536 UTF-8 bytes after trimming) and sends `thread/search/partial`
notifications with the request's `requestId` and a few results while it runs.
Partials may be dropped and may fall outside the final page: replace them with
the response.

`thread/search/stream/cancel` with `{requestId}`, on the same connection,
cancels it and returns `{}`; the search then ends with an error, or succeeds
when it finished first. Unknown and finished IDs are ignored.
`thread/search/cancel` cancels only `thread/search`.

## Thread list ID filters

`thread/list` takes `includedThreadIds` and `excludedThreadIds`, each up to
100 thread IDs. Omitted or null means no filter; an empty inclusion matches
nothing. An ID in both arrays is excluded. Invalid IDs and more than 100
entries return `-32602`. Send the same filters with each cursor.

With `useStateDbOnly: true`, `-32603` means the local state DB could not
serve the query, not that history is exhausted: retry. `nextCursor: null` in
a successful response means the end.

## Thread section moves

After `thread/section/move` the server broadcasts `thread/section/changed`
with `threadId` and the destination `sectionId` (null for a removal), also
for a move within a section.

## Shutdown admission errors

A server that is shutting down rejects new work with `-32600` and
`data: {"reason":"serverShuttingDown"}`.

## Thread read state (experimental)

`thread/read` returns `readState` for a local, persisted, ordinary user
thread, and `thread/list` returns `readStates`, a map from thread ID to read
state for the page's eligible threads. Null means read state is unavailable;
a thread missing from the map is ineligible (ephemeral, not yet persisted,
or not a user thread). Other responses carry none: after start, resume or
fork, call `thread/read`.

A read state is `{firstUnread, revision}`. `firstUnread` is null when read,
`{type:"threadStart"}` for an explicit unread mark, or `{type:"turn", turnId}`
for the earliest unread completed turn. `revision` is an opaque string that
changes with every new result; compare it only for equality, within one thread.

`thread/readState/update` takes `{threadId, expectedRevision, operation}`,
`operation` being `{type:"read"}` or `{type:"unread"}`. A revision that does
not match returns `-32600` with
`{reason:"readStateConflict", readState:<current>}`; do not retry blindly.

`thread/readState/changed` goes to every initialized experimental client when
a read state changes. Refresh the list after reconnecting.

## Guardian circuit-breaker errors

With `auto_review.circuit_break_action = "strict"`, a turn that Guardian
interrupts at its denial limit carries
`turn.error.codexErrorInfo = "tooManyDenials"` in notifications and history.
With `"default"` the turn is interrupted without that error.

## Model catalog and the default provider

`modelProvider/default/set` with `{"providerId": "<PROVIDER_ID>"}` selects a
configured provider for new threads and for `model/list` without a
`modelProvider`; it returns `ConfigWriteResponse`.

`model/list` takes `modelProvider` to list another provider's models. An
unknown ID returns `-32600` with `data.type = "modelProviderNotConfigured"`.
A gateway provider whose credentials cannot be used also returns `-32600`; when
its settings have changed since the start, the message asks for a restart.

## MCP App UI

`mcpToolCall.mcpAppUi` holds the tool descriptor's `resourceUri` and its
`preferredModelDisplayMode` (`inline` or `fullscreen`), in tool-call events
and in saved history. It is null when the descriptor names no supported mode;
`mcpAppResourceUri` then still has the URI.

`mcpServer/resource/read` takes an optional `_meta` object, forwarded to MCP
`resources/read`. The keys `x-codex-turn-metadata`, `threadId` and
`codex/connectionLease` are reserved, and for `codex_apps` also
`connector_id`, `link_id` and `_codex_apps.resource_uri`: a request that sets
one is rejected.

## Initial Daybreak choice (experimental)

`thread/start` takes `daybreakEnabled` for a persistent thread; the response
and `thread/started` report it as `thread.daybreakEnabled`. Change it later
with `thread/metadata/update`. It does not select
`turn/start.cyberAccessProgram`.

`daybreakProgramPropagationEnrolled: false` on `thread/start` opts the thread
out of Daybreak propagation, unless a managed requirement enables it.
`thread.daybreakProgramPropagationEnrolled` reports the live thread's
enrollment, and null for a thread read from storage.

## Application network policy

Managed requirements limit where the app server's own HTTP and WebSocket
traffic may go; the agent's own network requirements are separate, in
`network`. A network block defaults to `enabled = true` with an empty domain
map, which allows no external destination; `enabled = false` turns it off.

A domain key is an exact lowercase host name (no wildcard, URL or port), and
an allow entry permits HTTPS and WSS to that host.

The policy is loaded at startup and on config and account reloads; edits to a
local requirements file take effect then. A new policy cancels requests it
does not permit, an account change cancels outstanding requests, and a
policy that fails to load blocks all traffic.

While restrictions apply, OTLP exporters and AWS credential discovery and
signing are off. Git, SSH, shell and other subprocess traffic follows the
sandbox policy instead.

## User verification (experimental)

| Method | Params | Result |
| --- | --- | --- |
| `userVerification/status` | `{}` | `{credentialId, unavailableReason, unavailableMessage}` |
| `userVerification/enroll` | `{}` | `{credentialId, algorithm?, publicKey?}` |
| `userVerification/delete` | `{}` | `{}` |
| `userVerification/verify` | `{challenge, title, description}` | `{proof: {credentialId, signature}, biometricType}` |
| `userVerification/cancel` | `{requestId}` | `{}` |

- `status` reads local readiness without prompting. A null
  `unavailableReason` means the local checks passed, not that the key is
  registered with a backend.
- `enroll` creates or reuses the local key. `publicKey` is unpadded base64url
  SPKI-DER and `algorithm` is `ecdsaP256Sha256X962`; check that both are
  present before registering them. The client registers the key with the
  backend itself: get a challenge, sign it with `verify`, check the proof's
  `credentialId`, and submit.
- `delete` removes the local key; revoking it at the backend is the client's.
- `verify` signs 1 to 4096 challenge bytes with P-256 ECDSA and SHA-256.
  Challenge and DER signature are unpadded base64url; `title` is 1 to 256
  UTF-8 bytes, `description` at most 4096. `biometricType` is `"fingerprint"`
  for Touch ID and `null` when unknown.
- `cancel` takes the `id` of the status, enroll, delete or verify request on
  the same connection and acknowledges at once; the request it cancels ends
  with `cancelled/interrupted` unless it had already finished. Unknown IDs
  are ignored.

`enroll`, `delete` and `verify` work on local stdio and in-process
connections only. Disconnecting or changing the account cancels a running
operation. Cancelling or resolving an elicitation does not stop a `verify`
request: cancel it too, and discard a proof that arrives late. One operation
runs at a time; while an operating-system call outlives its cancellation,
others return `failed/providerError`.

Errors carry `{type, reason}` data, `type` being `invalidRequest`,
`unavailable`, `cancelled` or `failed`. An unsupported platform or a missing
ChatGPT account gives `unavailable/providerUnavailable`.

The server advertises `openai/elicitation.userVerification` to the hosted
plugin service for in-process TUI sessions and local stdio desktop sessions
with `experimentalApi`, on devices with biometric hardware.
`openai/userVerification` elicitations keep their optional `_meta` through
`mcpServer/elicitation/request`.

## Hosted Codex Apps MCP protocol

The hosted `codex_apps` server speaks the legacy MCP protocol unless
`codex_apps_mcp_2026_07_28 = true` is set under `[features]` or through
`experimentalFeature/enablement/set`; it falls back to legacy when the server
lacks the 2026-07-28 protocol. Other MCP servers follow `mcp_2026_07_28`.

`mcpServer/resource/read` takes `target: {connectorId, linkId}` to read from a
hosted app without tool discovery. A string `linkId` selects that account,
and `null` asks for access without authentication. `originCallId` with
`threadId` takes precedence over `target`.

## Project trust

`thread/start` records no project trust for a directory without a
project-root marker, a Git checkout or a `.codex` directory.

## Reviews

`review/start` runs the review on the thread given and returns it as
`reviewThreadId`. `delivery` is omitted, `null` or `"inline"`. To review on a
separate thread, pass the ID of a new one from `thread/start`. For custom
instructions that need the conversation's history, use `thread/fork` and
`turn/start` instead.

### Recorded Guardian reviews (experimental)

On an idle thread, `thread/guardianReview` assesses the given `toolCall`
without appending or running it. The result grants no permission to run it.

With `features.guardianv3.enabled = true`, start a thread with
`ephemeral: false` and `historyMode: "paginated"`, inject the history with
`thread/inject_items`, then call `thread/guardianReview` with `threadId` and
`toolCall`. Wait for the verdict before injecting more. `rootEvidence` is
rejected.

Without Guardian V3, use an ephemeral thread, inject the worker's history,
and pass the parent conversation's messages as `rootEvidence`:

```json
{
  "method": "thread/guardianReview",
  "id": 1,
  "params": {
    "threadId": "<THREAD_ID>",
    "toolCall": {
      "type": "function_call",
      "name": "exec_command",
      "call_id": "pending",
      "arguments": "{\"cmd\":\"git ls-files\"}"
    },
    "rootEvidence": {
      "messages": [{ "role": "user", "text": "List the tracked files." }],
      "missingUserInstructions": false,
      "missingAssistantContext": true
    }
  }
}
```

Messages are in order, with role `user` or `assistant`; the two `missing` flags
say whether messages of that side were left out. Send the evidence on every
review, and check `usedRootEvidence: true` and the `callId` in the result.

## Thread sampling (experimental)

`thread/sample` with `stream: true` sends `thread/sample/textDelta`
notifications (`requestId`, `delta`) to the requesting connection, without
commentary or reasoning. The response has the complete sample and the token
usage; discard the deltas when the request fails or `text` is null.

## Thread removal

`thread/archive` and `thread/delete` return `-32600` for a live internal
worker (a Guardian reviewer, for example) until its owner releases it.

## Environment information (experimental)

`environment/info` connects to the environment `environmentId` names and
returns its `shell` and its default `cwd` as a `file:` URI. The request times
out after 30 seconds once connected.

## Local rollout compression (experimental)

`rollout/compress` takes no parameters and returns `{}` at once, having
scheduled one background pass over the local rollout storage, whatever
`features.local_thread_store_compression` says. There is no progress or
cancellation, and failures go to the log. Every client of this Codex home
has to read compressed rollout files.

## Local Codex policy

`configRequirements/read` reports the `allow_local` requirement as
`requirements.allowLocal` (true when `requirements` is null). When false,
`thread/start` fails, as does `thread/resume` of a thread that is not loaded;
`thread/read` with `includeTurns: true` still shows saved history.

## Model provider admission

`configRequirements/read` reports `supportsIndependentSpeedModes: true` when
`features.fast_mode` and `features.ultrafast_mode` control Fast and Ultra
Fast separately.

A thread keeps the provider it was created with, also when another becomes
the default and when a resume request names another.

New work (a turn, steering, a review, compaction, a queue start, a goal
update) is rejected when the managed `model_provider` or `model_providers`
requirements stop matching that provider or cannot be loaded. The error's
`data` has `modelProviderNotConfigured` or `modelProviderPolicyConflict`.
Interrupting, stopping realtime, pausing or clearing a goal, and `thread/read`
keep working.

## Managed network requirements

In `requirements.toml`, shared network constraints go into
`[permissions.network]`:

```toml
[permissions.network]
enabled = true
```

`[network_proxy]` and `[experimental_network]` are read as the same table;
use one spelling per layer. `allowed_domains` and `denied_domains` each
replace the lower layers' list of that kind, and `allowed_domains = []`
clears lower grants; `[permissions.network.domains]` updates single hosts. A
host in both lists is denied. An empty `[permissions.network]` is rejected,
and no managed profile may be named `network`.
`configRequirements/read` returns the result in `requirements.network`.

In `config.toml`, `[features.network_proxy]` configures the proxy and
`[permissions.<profile>.network]` a profile's network settings. Managed
requirements override them and can start the proxy with the feature off.

## Amazon Bedrock authentication

Bedrock setup and login take an optional `providerId`: `amazon-bedrock`
(Mantle, the default) or `amazon-bedrock-runtime`. They fail when the provider
has `aws.credential_export` configured, which cannot be combined with
`aws.profile`.

The application network policy applies to AWS credential and region requests
and to the Bedrock endpoint. `credential_process` commands of an AWS profile
are run by the AWS SDK, outside that policy; credential exporters and AWS
reauthentication commands need an unrestricted policy.

`account/bedrock/checkGovCloudRequirements` (experimental) with `{}` returns
`{ isGovCloud, shouldWarn }`. For a GovCloud region it warns unless login is
API-only and the application network policy is on with an allow entry for
the Bedrock endpoint's domain. Other providers and commercial regions return
false for both.

## Stored thread attachments

An attachment records a resource that belongs to a thread (a pull request,
for example), apart from the conversation's history. It is identified by
thread, `attachmentType` and `identityKey` (at most 256 bytes each), carries a
JSON `payload` of at most 64 KiB, and the thread need not be loaded.

- `thread/attachment/add`: adding the same type and key again returns the
  attachment already there.
- `thread/attachment/list`: one thread's attachments, at most 100 a page,
  ordered by creation time. A thread holds at most 100.
- `thread/attachmentOwner/list`: the threads that have a given
  `attachmentType` and `identityKey`, as `data: [{threadId, archived}]`;
  `archived` filters (`true`, `false`, or omitted for both).
- `thread/attachment/remove`: returns `{}`.
- `thread/attachment/updated`: broadcast after an attachment is created or
  removed, not for a repeated add or a remove of nothing.

```json
{ "method": "thread/attachment/add", "id": 20, "params": {
    "threadId": "thr_123",
    "attachmentType": "pull_request",
    "identityKey": "[\"github.com\",\"<OWNER>\",\"<REPOSITORY>\",123]",
    "payload": { "url": "https://github.com/<OWNER>/<REPOSITORY>/pull/123" }
} }
{ "id": 20, "result": {
    "outcome": "created",
    "attachment": {
        "id": "01984de2-8f74-7c91-a3b2-5c5e937cf318",
        "attachmentType": "pull_request",
        "identityKey": "[\"github.com\",\"<OWNER>\",\"<REPOSITORY>\",123]",
        "payload": { "url": "https://github.com/<OWNER>/<REPOSITORY>/pull/123" },
        "createdAt": 1750000000
    }
} }
{ "method": "thread/attachment/updated", "params": {
    "threadId": "thr_123",
    "attachmentType": "pull_request",
    "identityKey": "[\"github.com\",\"<OWNER>\",\"<REPOSITORY>\",123]",
    "attachmentId": "01984de2-8f74-7c91-a3b2-5c5e937cf318",
    "operation": "deleted"
} }
```

For a pull request, use
`JSON.stringify([canonicalHostname, lowercaseOwner, lowercaseRepository, pullRequestNumber])`
as the key, so that every client adds and removes the same one.

A fork that is not ephemeral copies the source thread's attachments, with new
IDs and no `updated` notifications; when the copy fails the fork still
succeeds, without them. Deleting a thread removes its attachments.

## Thread plugin settings

In `thread/start` config, a plugin entry such as `"notes@market": {}` lists
the plugin and inherits `plugins._default.enabled`; an empty
`plugins._default` means `enabled = true`. An explicit
`plugins."<PLUGIN>@<MARKETPLACE>".enabled` overrides the default, but a plugin
disabled at its source stays disabled. `plugin/list`, `plugin/installed`,
`plugin/read` and `plugin/share/list` report the effective `enabled`;
`plugin/search` reports `enabled: false`.

`thread/settings/update` and `turn/start` take `disabledPluginIds`, a list of
`PluginSummary.id` values (`<PLUGIN>@<MARKETPLACE>`). A list replaces the
selection, omission or `null` keeps it, `[]` clears it. It also hides the
Apps tools of an excluded plugin's connectors, which `enabled: false` alone
does not. Read it from `threadSettings.disabledPluginIds` in
`thread/settings/updated`, or from the `thread/start`, `thread/resume` and
`thread/fork` responses.

## Environment settings

`turn/settings/update` replaces the environments for the later steps of the
running turn; `thread/settings/update` for future turns. Both take the
`environments` list of `turn/start`: omission or `null` keeps the selection,
`[]` clears it. `thread/settings/update` with `cwd` and no list selects that
directory's default environments. `thread/settings/updated` reports the
changes that took effect.

`thread/environment/attach` (experimental, for a trusted stdio host) adds a
registered environment to a running thread: pass `threadId`, the active
`turnId`, `environmentId` and `cwd`. It returns `{}`; the environment is
there from the next model step and in later turns, and the model targets it
with `environment_id` on `exec_command`.

## Thread personality setting

`thread/start`, `thread/resume`, `thread/settings/update` and `turn/start`
accept `personality`, but `friendly` and `pragmatic` select no style, and
`model/list` returns `supportsPersonality: false` for every model. `none`
removes the `# Personality` section from instructions prepared from the model
catalog.

## MCP servers

`mcpServer/startupStatus/updated` reports each server's startup state. On
`ready` or `failed`, `durationMs` is the time that startup attempt took; it
is null otherwise, and for a reused connection.

`mcpServerStatus/list` returns, for an HTTP server, the configured endpoint
in `httpUrl` and its origin in `httpOrigin`, and for every initialized server
its advertised capabilities in `serverCapabilities`.

- `serverName` limits discovery to one server; an unknown name returns an
  empty page.
- `threadId` uses that thread's MCP connections and tool catalog.
- `connectorId` keeps only the tools whose `_meta.connector_id` or
  `_meta.connectorId` equals it. Repeat it on each page.

`mcpServer/oauth/login` returns only HTTP(S) authorization URLs.

`config/mcpServer/reload` returns an error when a loaded thread rejects the
refreshed enterprise policy. That thread keeps its configuration with
enterprise MCP disabled, and the other threads are refreshed all the same.

## Enterprise sign-in

Call `mcpServer/oauth/login` with a configured server's `name` and its
connected `threadId`, open the returned `authorizationUrl`, and match
`mcpServer/oauthLogin/completed` by `loginId`. A second sign-in cancels the
first; `account/login/cancel` cancels explicitly. The saved grant is used
from the next session.

## Rolled-back history

To drop turns from a paginated thread, use `thread/revert`. A rollout may
hold `ThreadRolledBack` events: resuming, reading and forking such a thread
replays them, so only the surviving history shows.

## Account identity

`account/read` returns a nullable `userId` beside `account`: the ChatGPT user
ID for ChatGPT and personal access token sessions, `null` for API-key and
signed-out ones. `getAuthStatus` returns no bearer token for a personal
access token session.

`account/voiceSettings/read` (experimental) returns the selected ChatGPT
voice and the available ones (ID, display name, description, accent, preview
URL); `spokenLanguage` asks for localized previews.
`account/voiceSettings/write` with `{ "voice": "<VOICE_ID>" }` saves one.

`account/securitySetup/read` returns an optional security reminder for the
saved ChatGPT login, or `notice: null`. A notice names its account and user
IDs: discard it after an account change, and validate its text and action URL
before showing it.

## Selected workspace routing

`account/read` returns `workspaceRouting` (experimental): the selected
ChatGPT workspace's `chatgptAccountId`, its HTTPS `backendOrigin` and
`accountRoutingOverride` (`us`, `us_cr` or `NO_CONSTRAINT`). It is `null` for
API-key and signed-out accounts, and for ChatGPT credentials without a
selected workspace.

The server discovers routing at startup, on login and on a workspace switch,
then sends `account/updated`; a connection initialized later gets one too,
with `reason: "workspaceRoutingReady"`. Reread `configRequirements/read` and
`account/read` after it. When discovery fails, `account/read` returns an
error, and the next read tries again.

Requests to the model wait for discovery. `us` and `us_cr` are sent as the
`x-openai-account-routing-override` header. A required `chatgpt_base_url`
must have the discovered origin. API-key providers skip discovery.

## Workspace switching (experimental)

For a managed ChatGPT login, `accountSession/list` returns an opaque
`sessionId` and the selected workspace; `refreshWorkspaceMetadata` fetches
the user's memberships.

`accountSession/switch` takes that `sessionId` and the target workspace's
`accountId`. The server stops the loaded threads (`thread/closed`), switches,
and sends `account/updated`; when the new workspace's routing cannot be
validated it goes back to the previous one. Selecting the current workspace
changes nothing.

With `allowBrowserLogin: true`, a workspace that requires SSO returns
`loginId` and `authUrl`: open the URL and wait for `account/login/completed`,
or call `account/login/cancel` to stay. Government workspaces need a
separate sign-in.

## Windows sandbox

`windowsSandbox/readiness` returns the configured backend's `status`:

| `status` | Meaning |
| --- | --- |
| `ready` | Nothing to set up: `unelevated`, MXC, or `elevated` once its setup is done. |
| `updateRequired` | `elevated` is configured and its setup has to run. |
| `notConfigured` | No Windows sandbox is configured, or the server runs on macOS or Linux, the systems ccn is built for. |

`windowsSandbox/setupStart` with `mode` `elevated` or `unelevated` returns
`{"started": true}`, and `windowsSandbox/setupCompleted` reports `success` and
`error`. The `allowedWindowsSandboxImplementations` requirement limits these two
modes; MXC needs no setup and is not limited by it.

Under MXC, `command/exec` streams and controls processes as elsewhere, with
ConPTY when `tty` is set; the other two backends buffer output and do not
support process control or custom output caps.

## Gateway OAuth sign-in

A provider gets its gateway token through browser OAuth or from a command.

A client with its own sign-in UI sets
`initialize.capabilities.explicitGatewayOauth: true` and calls
`account/gatewayOAuth/read` on every new connection before any authenticated
request. Then only `account/gatewayOAuth/login` opens a browser, and requests
that need sign-in fail at once. The setting holds for the whole process.
Without the capability (the TUI), the browser opens automatically.

- `account/gatewayOAuth/read` returns `providerId`, `providerName`,
  `required`, `supportsDeviceAuth`, `status` and `error`, without refreshing
  tokens. `required` says the provider uses gateway OAuth, signed in or not;
  `status` is `notReady` or `succeeded` (credentials are stored, not verified
  against the gateway). With a credential command, `required` is false and
  `status` null.
- `account/gatewayOAuth/login` starts browser authorization. The connection
  gets `account/gatewayOAuth/changed` with `status: "started"` and `authUrl`,
  to open in a browser that reaches the server's callback port; the request
  returns `{"prompt": null}` once the credential is saved.
- With `deviceAuth: true`, login returns a `prompt` with `verificationUrl`,
  `userCode` and `loginId` (or null when the saved credential can be used),
  and `account/gatewayOAuth/changed` with that login ID reports the outcome.
- One login runs at a time. A provider that needs an OpenAI account needs that
  sign-in first.
- `account/gatewayOAuth/cancel` takes no params, cancels the connection's
  login and returns `{}`; the login request fails. Closing the connection
  does the same.
- `account/gatewayOAuth/changed` reports `notReady`, `started`, `succeeded`
  or `failed` with an optional `error` and the `providerId`, for every
  provider that shares the credential. It never contains tokens.

Read and login take an optional `modelProvider`
(`{"modelProvider": "<PROVIDER_ID>"}`); without it they use the current
provider. An unknown or forbidden provider is an error.

To take the token from a command, set
`[model_providers.<id>.gateway_oauth.credential_export]`: `command`, optional
`args` and `timeout_ms` (default 30000). The command prints one access token,
which is cached in memory; after a 401 it is run once more. It replaces the
OAuth settings (`authorization_url`, `token_url`, `client_id`), and the
catalog URL must have the inference URL's origin.

`model/list` checks gateway authentication before returning cached models.

## Configuration server sign-in during startup

For `[gateway.auth]` and `[config_server.oauth]`, discovered OAuth endpoints
are asked for the scopes in the protected resource's `scopes_supported`;
`scopes` in the same table overrides them (`scopes = []` for none).

```sh
ccn app-server --print-startup-config
```

reads the requirements and prints them as JSON without starting the server.
When a required configuration server needs a new OAuth grant, it exits with
an error whose `data` has `"reason": "configServer"` and
`"action": "configServerLogin"`.

`ccn app-server --startup-oauth` does the same over stdin and stdout, and can
sign in. It takes one JSON request per line, with no `initialize`:

1. `{"id":0,"method":"configRequirements/read"}` returns the requirements
   with an `appServerVersion` field, or the `configServerLogin` error.
2. `{"id":1,"method":"account/gatewayOAuth/login","params":{"target":{"kind":"configServer"}}}`
   starts the sign-in. An `account/gatewayOAuth/changed` notification with
   `"status":"started"` carries the `authUrl` to open; the request returns
   `{"prompt":null}` when the sign-in is done.
3. `{"id":2,"method":"account/gatewayOAuth/cancel"}` or closing stdin cancels.
4. Send `configRequirements/read` again to read the requirements with the
   new credentials.

## Provider spend in account usage reads

Set `model_providers.<id>.usage_url` to the URL of a gateway's
`GET /v1/usage/me` endpoint. `account/rateLimits/read` then reads that
provider's usage with the provider's credentials; `threadId` selects a loaded
thread's provider instead of the default one.

When the thread's provider has neither `usage_url` nor ChatGPT
authentication, the request fails with `-32600` and
`error.data.reason = "usageUnavailable"`; do not retry without `threadId`,
which would return another account's limits.

Monthly spend is in `rateLimits.individualLimit` and its
`rateLimitsByLimitId` entry: `unit` (`"usd"`, or `"credit"` for ChatGPT spend
controls), decimal strings `used` and `limit`, an integer `remainingPercent`
and `resetsAt` in Unix seconds. An uncapped user has `limit: "unlimited"` and
`remainingPercent: 100`. `rateLimits.spendControlReached` says whether the
cap is reached; rounding can show 0% before it is.

## Item history anchors

A `ThreadItem` has `startedAtMs` and `completedAtMs` (Unix milliseconds, or
`null`), in notifications and in history.

`thread/items/list` takes as `cursor` a string from an earlier response or an
item anchor, `{"type":"item","itemId":"<ITEM_ID>"}`, which starts right after
that item in the requested order. An anchor needs `turnId`, and the item must
be in that turn; otherwise the request returns `-32602`. Continue with the
returned `nextCursor`.

With `"deferOutput": {"commandExecution": true, "mcpToolCall": true}`
(experimental, needs `turnId`), completed items come without their output
and with `outputDeferred: true`:

- a command that exited with zero and has output: `aggregatedOutput: null`;
- an MCP tool call whose result is only plain text blocks:
  `result.content: []`. Results with a UI, metadata, structured content, or
  text that starts with a JSON object, array or Markdown fence stay whole, as
  do those of the built-in `codex_app` server.

`thread/items/read` with the turn and item ID returns the output (for an MCP
result over 64 KiB, the preview that was saved).

## Model provider configuration

`modelProvider/list` with `{}` lists OpenAI and the providers defined under
`[model_providers.<id>]`. Each entry has `id`, `name`, `canEdit`, `baseUrl`
(null when unset or not fit to show) and `settings`, whose `type` selects the
rest:

| `settings.type` | Fields |
| --- | --- |
| `openai` | none |
| `bedrock` | `profile`, `region` |
| `gcp` | `projectId`, `location`, `credentialFile` (a path on the server's host) |
| `customGateway` | `auth`, with `mode` `none`, `environmentVariable` (`envKey`) or `externallyConfigured` (nullable `envKey`; authentication the form cannot show) |

`defaultProviderId` is the selected default and `canChangeDefault` says
whether requirements allow another. `canEdit` says that at least one field
can be changed in the user's configuration: AWS profile and region for
Bedrock, project, location and credential file for GCP, name, URL and
environment-variable authentication for a custom gateway. Credentials are
never shown.

`modelProvider/config/write` takes a `settings` patch and returns
`{ "provider": ModelProviderSummary }`. Omitted fields keep their values, and
`null` removes the user's override. Without `providerId`, a `customGateway`
patch with `name` and `baseUrl` creates a gateway:

```json
{ "settings": { "type": "customGateway", "providerId": "<PROVIDER_ID>", "name": "<NAME>", "envKey": null } }
{ "settings": { "type": "bedrock", "providerId": "amazon-bedrock-runtime", "region": "us-east-1" } }
{ "settings": { "type": "gcp", "providerId": "gcp", "credentialFile": null } }
```

A gateway cannot be named `OpenAI`, `Amazon Bedrock`,
`Amazon Bedrock Runtime` or `Google Cloud Vertex AI`. With
`auth.mode` `externallyConfigured`, a write to `envKey` is rejected; other
edits keep the authentication, headers and query parameters that are not
shown. Saving selects no default and contacts no provider.

Administrators restrict providers with `allowed_model_providers` in
`requirements.toml`:

```toml
allowed_model_providers = ["company", "openai"]

[model_providers.company]
name = "Company"
base_url = "https://company.example/v1"
```

The first ID is the default, a `model_provider` requirement pins one, and
every ID but `openai` needs its definition in the requirements. Local
definitions and `openai_base_url` cannot redirect an allowed provider. An empty
list allows no provider. With a managed `[gateway]`, the enrolled gateway is
always allowed and is the default; an omitted or empty list allows only it.

## GCP provider account

`account/gcp/setup` (experimental) configures the built-in Vertex AI provider
and selects it. It returns `{}`.

| Param | Meaning |
| --- | --- |
| `projectId` | Google Cloud project ID. Required. |
| `location` | Default `global`. |
| `credentialFile` | Absolute path of a credential file on the server's host. Omitted or `null`: Application Default Credentials, `GOOGLE_APPLICATION_CREDENTIALS` included. |

Setup fails when another configuration layer sets
`model_providers.gcp.base_url`, or when clearing `credentialFile` would
bring back a `credential_file` inherited from the base `config.toml` (remove
it from the file the error names). Afterwards `account/read` reports
`{ "account": { "type": "gcp" }, "requiresOpenaiAuth": false }`.

Credential failures carry `error.data.reason`:

| Reason | Meaning |
| --- | --- |
| `gcloudNotInstalled` | `gcloud` is not on the server's `PATH`. |
| `credentialFileInvalid` | The path is invalid or the file unreadable. |
| `authCommandFailed` | The token command failed; run `gcloud auth application-default login` on the server's host. |

## Managed OpenTelemetry configuration

`configRequirements/read` shows the managed `otel` settings, and
`config/read` applies them to the effective configuration. A write that
overlaps a managed setting is rejected. Exporter header values are redacted
in every read.

A system `requirements.toml` or an MDM payload can set `otel.headers_helper`,
the absolute path of an executable, and
`otel.headers_helper_refresh_interval_ms`, in the same layer as the OTLP HTTP
exporters that take its headers. When the executable is missing or fails,
exports that depend on it pause until a refresh succeeds.

A required tracestate field such as `otel.tracestate.vendor.tenant` protects
itself and its ancestors; sibling fields stay writable.
