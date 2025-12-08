FROM rust:alpine as builder

WORKDIR /usr/src/puppybot
COPY . .

RUN cargo install --path .

FROM debian:bullseye-slim
COPY --from=builder /usr/local/cargo/bin/puppybot /usr/local/bin/puppybot
WORKDIR /puppybot

CMD ["puppybot"]

LABEL "org.opencontainers.image.source" "https://github.com/zyllian/puppybot"
