# codex-chatgpt

Requests to the ChatGPT backend at `config.chatgpt_base_url` for the directory of apps (connectors). `codex-app-server` is its only user.

The public module is `connectors`:

| Function | What it returns |
| --- | --- |
| `list_all_connectors_with_options` | The directory's apps merged with the apps that plugins declare; `force_refetch` skips the cache. |
| `list_cached_all_connectors` | The same list from the cache alone, or `None` when nothing is cached. |
| `read_connector_metadata` | Display metadata for the given app ids, and the ids the backend did not return. |
| `connectors_for_plugin_apps` | The entries of a list of apps that the given plugin app ids name. |
| `merge_connectors_with_accessible` | A list of apps merged with the accessible ones. |

The two list functions return an empty list when the apps feature is off for the account. Every request needs a ChatGPT sign-in (`jjcn login`) and times out after 60 seconds.
