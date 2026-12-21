# Loading, skipping and failure

Packet 52 carries no fields. The server identifies the sending slot from the session and marks it loaded. Only slots still playing count towards the loading barrier. The room receives empty packet 53 after the last required acknowledgement. The reference predicate can fire again on duplicate input. An implementation should track release per round.

Empty 60 marks the sending slot skipped. Packet 81 carries the sender’s i32 **user ID**. It precedes empty 61, which releases the room once all playing slots have requested skip. The reference calls its broadcast helper with the default lobby fanout for 81 and disables lobby fanout for 61. Whether Stable needs lobby delivery is unresolved.

Empty 56 announces failure using 57 with an i32 **slot index**. It does not remove that slot from the completion barrier. Capture the subsequent 49 separately. Timing tolerance, client retransmission, handling of a missing loader, and the effect of a late skip remain unverified.

Community evidence only. osuAkatsuki/bancho.py @ f10c03a3969c1b48a0cf9a423384653633c52fba, app/api/domains/cho.py (MatchLoadComplete, MatchSkipRequest, MatchFailed), app/objects/match.py (Match.enqueue).
