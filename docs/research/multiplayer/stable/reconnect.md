# Session loss and recovery

A completed poll does not imply departure. The community server distinguishes explicit room part, session logout and an inactive session. app/bg_loops.py _disconnect_ghosts compares last receive time against its inactivity threshold and calls Player.logout. In app/objects/player.py that method calls leave_match before unregistering the session. Other members then see the same host election or cleanup as on an explicit part. The threshold is deployment policy.

The cited join path allocates an open slot on fresh admission. These sources establish no room-resume token, slot reservation or in-flight score replay contract. For a fresh authenticated session, exercise discovery followed by normal password-checked admission. Record separately what Stable attempts after one delayed poll, after expiry, and after a client restart.

Proposed recovery test: let host A's session expire with B present. Observe B's host notification and state. Reconnect A with a fresh session and check that a stale queued command cannot restore host authority. Repeat with no B and confirm the room disappears. Correlate lifecycle events using local session aliases and room generations so ID reuse cannot be mistaken for recovery.
