# A container with the server program:
#
#   cargo build --release --bin server --no-default-features --features server
#   tools/package.sh --server
#   docker build -t {{project-name}}-server -f tools/Dockerfile dist/server-linux
#   docker run -d -p 7777:7777/udp -v "$PWD/server:/data" {{project-name}}-server
#
# Make that folder first, for the user with ID 1000, or change the ID below.
# The first run writes server.toml to it and uses it from then on. Bans, the
# log and unsent results stay there too. For the service, add `--service` at the
# end, publish its port with `-p 8080:8080` instead, and set
# listen = "0.0.0.0:8080" in service.toml.
#
# With `steam = true`, copy linux64/steamclient.so from SteamCMD to
# .steam/sdk64/ in that folder.
#
# It has to be at least as new as the Linux you build on, or the program asks
# for a newer glibc than the container has.
FROM debian:trixie-slim
COPY . /opt/server
RUN useradd --create-home --home-dir /data --uid 1000 server
USER server
WORKDIR /data
ENTRYPOINT ["/opt/server/server"]
