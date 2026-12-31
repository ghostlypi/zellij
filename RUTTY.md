# This copy of Zellij

The branch `rutty` is Zellij v0.46.2 with the changes that
[rutty](https://jit.ghostlypi.com/ghostlypi/rutty) needs, one commit each:

- a floating pane stays under the mouse when it is dragged into the window's edge
- every pane has rutty's output modes: live, jump and log
- drawing at the frame rate that rutty asks for, up to 1000 a second

rutty builds it with `./bundle-zellij.sh` and uses it only inside its own windows. All other branches and
tags are Zellij's own. For a newer Zellij: fetch `upstream`, then `git rebase --onto vNEW v0.46.2 rutty`.
