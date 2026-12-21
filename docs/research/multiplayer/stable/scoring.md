# Score updates and results

Client 47 carries a score frame. Server 48 preserves the frame while setting payload offset 4 to the authenticated sender’s zero-based slot. Broadcast to room channel members, including the sender, with lobby fanout disabled. The community relay reads raw bytes, while the structured reader expects 29 bytes plus two little-endian f64 values when ScoreV2 is present. The resulting extended size is 45 bytes. The relay comment referring to eight extra bytes conflicts with the reader. Obtain a ScoreV2 capture before asserting client compatibility.

Match win conditions are 0 score, 1 accuracy, 2 combo and 3 ScoreV2. These are room settings. Packet 58 signals completion and carries no rankings. The community server separately computes optional scrim points from submissions. The client's ranking, tie handling, and relationship between final score updates and the results screen require direct observation. Test two different final scores and a tie, recording the last 48, each 49, the 58 and subsequent state update.

Community evidence only. osuAkatsuki/bancho.py @ f10c03a3969c1b48a0cf9a423384653633c52fba, app/packets.py (BanchoPacketReader.read_scoreframe), app/api/domains/cho.py (MatchScoreUpdate, MatchComplete), app/objects/match.py (MatchWinConditions, Match.await_submissions).
