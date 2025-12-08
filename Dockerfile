FROM rust:latest AS builder

WORKDIR /usr/src/puppybot
COPY . .

RUN cargo install --path .

WORKDIR /puppybot

CMD ["puppybot"]

LABEL "org.opencontainers.image.source" "https://github.com/zyllian/puppybot"
