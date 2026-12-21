# Questions requiring independent observations

| Unknown | Discriminating observation |
|---|---|
| Can initial 27 safely use the same concealed-password marker as 26? | Enter a populated lobby and join a locked room with a manually supplied password. Compare both packet forms without storing credentials. |
| Does 26 alone create a visible listing? | Keep an observer in an initially empty lobby while another session creates a room. Record first incoming room packet and listing visibility. |
| Which messages gate the results screen? | Compare round completion when both finish, one fails, and one leaves. Record 48/57/58/26 relative order and each screen transition. |
| What happens to barriers on disconnect? | Remove the final outstanding loader, skipper or finisher in separate rounds. Check whether survivors advance or return to room. |
| How are countdowns cancelled? | Start a delayed round, change map, transfer host or empty the room. Timestamp chat, round-start packet and UI separately. |
| Does Stable restore room or spectator state after transient loss? | Separate delayed poll from genuine session expiry and fresh login. Record client requests after each. |
| Which score and replay variants occur? | Use original local charts and record bounded field layouts by ruleset and scoring mode. Distinguish forwarded data from data independently decoded. |
