# Play a match

Open two terminals in the Relay directory and run `cargo run` in each.
Use the same build in both windows. One player can host without a separate
server process.

1. In the first window choose **Play online → Host a match**. Host by
   address. The default port is 7777.
2. In the other choose **Play online → Join by address**. Enter
   `127.0.0.1:7777` if you used the default port. Loopback keeps both
   players on your own computer.
3. Choose **Ready** as the guest and start the match from the host's lobby. Watch the two squares. Your
   gold square should be the white one in the other window.
4. Drive the guest through the right gate. The guest's label should
   switch to left. The host's own count should stay zero. Relay shows
   only your own total even though both copies know both scores.
5. Open the guest's pause menu. Move on the host. The match should keep
   running. Leave as the guest and check that the host loses one runner.

## What if a third player arrives?

A late joiner needs the current score, the other players' positions and a
new runner of their own. They don't need a replay of every gate crossing.
Try joining after the host has scored. The new player's next gate is right,
even if the host is going left.

To make this visible, change `show_score` to query all runners and display
their totals. Add a replicated slot to each runner if you want stable row
labels. Entity IDs can differ between worlds. A player slot can be reused
after a departure, so keep a season leaderboard separate.

For a host that can leave without ending the match, [run a dedicated
server](servers.md). For the details of which systems run on each copy,
see [prediction and authority](multiplayer.md).
