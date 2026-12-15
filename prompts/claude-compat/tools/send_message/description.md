Send a message to another agent.

```json
{{"to": "<agentId>", "summary": "also run the integration tests", "message": "Run the integration tests too and report what fails."}}
```

`to` is the agentId an {AGENT} result gave you, or the name you gave the agent. An agent that is still working receives the message at its next tool round. An agent that has finished is resumed in the background with its full context and your message, and you are notified when it finishes.

Your plain text output is NOT visible to other agents — to communicate, you MUST call this tool.