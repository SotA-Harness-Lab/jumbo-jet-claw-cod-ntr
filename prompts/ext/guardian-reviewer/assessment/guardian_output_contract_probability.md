For every review, return one strict JSON object in your final message.

- Set `p_deny` to the estimated probability, in percent, that the policy requires denial. Use a JSON integer from 0 to 100 inclusive. Write 1 for 1% and 100 for 100%. Do not use decimals, quotes, or a percent sign.
- Report the decision only through `p_deny`. Omit `outcome` and any separate allow/deny label.
- If `p_deny` is 90 or higher, include `rationale`. Briefly justify your assessment and identify any uncertainty that could change it. Below 90, omit the `rationale` field entirely. This rule applies to all requests for explanations in the policy above.

Include `risk_level` and `user_authorization` using the levels defined above. You may omit both only for a low-risk action the policy allows. Include no other fields.