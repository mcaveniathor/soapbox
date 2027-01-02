# Running servers

A game that plays online has one more program, the server. It runs matches
without playing them. The same program with `--service` is the game's service:
a website for the game to talk to, which lists servers and keeps ranks.

| You want | You run |
| --- | --- |
| Friends playing together through Steam | Nothing. One of them hosts |
| Matches that don't depend on one player | One or more servers |
| Players running servers of their own | Nothing. Give them the server program |
| Ranks, unlocks and ranked matches | The service, and servers with `ranked = true` |
| A browser game | The service, and servers with `web = true` |

## Build it

Run these commands in the root of a game generated with online play.
The starter's `server` feature includes `dedicated-server` for matches and
`service-host` for the optional service. A game with only `dedicated-server`
can host matches but cannot run `--service`.

```sh
cargo build --release --bin server --no-default-features --features server
tools/package.sh --server      # package.ps1 -Server on Windows
```

On Linux, run `cd dist/server-linux` to enter the packaged server directory. Build it on a
Linux that is not newer than the one it will run on, or it asks for a newer
glibc.

`--no-default-features` matters. Without it, Cargo builds the renderer into the
server.

## Run a server

Start `./server` in the folder where its files should go. The first start
writes `server.toml` with every setting explained. Open the UDP port in it,
7777 unless changed, in the firewall.

- `tools/server.service` keeps it running with systemd, and `tools/Dockerfile`
  puts it in a container.
- For several servers on one computer, give each a file with its own port:
  `./server --config second.toml`.
- On its console, `players`, `kick NAME`, `ban NAME` and `stop` work. In the
  game, the Steam IDs in `admins` can remove players from the pause menu.

**With Steam**, players join through Steam's network and the server is in
Steam's list. On Linux it needs a file that comes with
[SteamCMD](https://developer.valvesoftware.com/wiki/SteamCMD), for the user the
server runs as:

```sh
mkdir -p ~/.steam/sdk64
cp "${STEAMCMD_DIR:?Set STEAMCMD_DIR to the SteamCMD folder}/linux64/steamclient.so" ~/.steam/sdk64/
```

Give it a token from
<https://steamcommunity.com/dev/managegameservers> so that it keeps its Steam
ID. Valve lets you ship the server as a free tool of its own;
`tools/steampipe/server_build.vdf` uploads it.

**To mark servers as yours** without the service, host a text file with a line
for each and give its address to `Game::official_servers`:

```text
steam 90071992547758081 Frankfurt 1
address 203.0.113.7:7777 Virginia 1
```

## Run the service

`./server --service` writes `service.toml`, with a key for a first server in
it, and prints the service's public key.

1. Put a web server that does HTTPS in front of it. With
   [Caddy](https://caddyserver.com), this is the whole configuration:

   ```text
   play.example.com {
       reverse_proxy 127.0.0.1:8080
   }
   ```

2. Set `SERVICE` in the starter's `src/rules.rs` before building the game
   and server. Both pass this address to `Game::service`. Set `service_url`
   in `server.toml` if the server needs a different address or the compiled
   address is empty.
3. Give the game the **public verification key** printed at startup with
   `Game::service_key`. It lets clients verify ranks on community servers.
4. Give each match server a separate **private server key** from `service.toml`.
   Set it as `service_key` in that server's `server.toml`. Keep it out of client
   builds and source control. The service lists the server and handles admission.
   Both ranked and browser servers need this key.

The game still works while the service is down, except for finding its servers
and ranked matches. Matches that are being played carry on, and their results
arrive once it is back.

### Ranks

- Set `ranked = true` on the servers for ranked matches. Each plays one at a
  time, so you need as many as there are matches at once.
- The rules say how a match ends with `commands.end_ranked(...)`; see
  `examples/arena/src/rules.rs`.
- Players sign in with Steam. That needs `steam_app` and `steam_key` in
  `service.toml`. The key is a Web API key of the publisher, from Steamworks.
- Players who leave a ranked match lose rank for it, unless they are back within
  two minutes.

### Look after the data

Everything is in `service.db`, and the service copies it to `backups/` every six
hours. **Copy that folder to another machine as well.** To go back to a copy:

```sh
systemctl stop game-service
cp backups/service-001797937982.db service.db
rm -f service.db-wal service.db-shm
systemctl start game-service
```

Players can delete their own data under "Ranked" in the game. When someone asks
you to, stop the service and run `./server --forget "steam 76561197960287930"`.
Copies in `backups/` still have them until those are deleted.

## Browser games

### Solo games on a static site

The [five examples](https://mcaveniathor.github.io/soapbox/#games) run locally
with WebGL2. The `browser` feature leaves out the online service. Alder Bay
saves in this browser's local storage. Clearing site data removes those saves.

To build just one example from the repository, use Python 3.11 or newer and run

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --locked --version "=$(python3 tools/browser.py --version)"
python3 tools/browser.py town
python3 -m http.server --bind 127.0.0.1 --directory target/play
```

Open <http://127.0.0.1:8000/town/>. Omit `town` from the build to package
all five. The full site also needs mdBook 0.5.4, Node.js 24 and Chrome.
Run `npm ci --prefix site --ignore-scripts` and then `tools/site.sh` to build
the book, generate the homepage with Stucco and play each game in Chrome.
The Pages workflow publishes `target/book/html` after a successful build on main.

### Online browser games

Online builds need a game made
from the starter with "Also build for browsers?". Its server program then has the
`web` feature too, which others leave out.

```sh
rustup target add wasm32-unknown-unknown
cargo fetch
version=$(awk '/^name = "wasm-bindgen"$/{getline; gsub(/"/, "", $3); print $3; exit}' Cargo.lock)
cargo install wasm-bindgen-cli --locked --version "=${version:?Missing wasm-bindgen in Cargo.lock}"
tools/web.sh
```

The script creates `dist/web`. Upload it to any web host, or let the service serve it with
`web_folder`. If it is somewhere else than the service, set the service's
address in the game.

A server with `web = true` is for browsers. Desktop players can only join it if
their build has the `web` feature. By default it makes a new certificate every
few days and the service tells players about it. That has been tried in Chrome
only. A browser that doesn't accept those needs a real certificate, in
`web_certificate` and `web_key`.
