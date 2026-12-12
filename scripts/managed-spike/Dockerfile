FROM debian:12-slim

ARG NODE_VERSION
ARG NODE_SHA256
ARG CLAUDE_CODE_VERSION
ARG CODEX_VERSION
ARG CODEX_SHA256

RUN apt-get update \
 && apt-get install -y --no-install-recommends ca-certificates curl xz-utils util-linux procps git \
 && rm -rf /var/lib/apt/lists/*

RUN curl -fsSL -o /tmp/node.tar.xz "https://nodejs.org/dist/v${NODE_VERSION}/node-v${NODE_VERSION}-linux-x64.tar.xz" \
 && echo "${NODE_SHA256}  /tmp/node.tar.xz" | sha256sum -c - \
 && tar -xJf /tmp/node.tar.xz -C /usr/local --strip-components=1 \
 && rm /tmp/node.tar.xz

RUN npm install -g "@anthropic-ai/claude-code@${CLAUDE_CODE_VERSION}" \
 && npm cache clean --force

RUN curl -fsSL -o /tmp/codex.tar.gz "https://github.com/openai/codex/releases/download/rust-v${CODEX_VERSION}/codex-x86_64-unknown-linux-musl.tar.gz" \
 && echo "${CODEX_SHA256}  /tmp/codex.tar.gz" | sha256sum -c - \
 && mkdir /tmp/codex \
 && tar -xzf /tmp/codex.tar.gz -C /tmp/codex \
 && install -m 0755 /tmp/codex/codex-x86_64-unknown-linux-musl /usr/local/bin/codex \
 && rm -rf /tmp/codex /tmp/codex.tar.gz

RUN useradd --uid 1001 --create-home --shell /bin/sh agent

COPY managed-spike/ /spike/
COPY agent-e2e/stub-model.mjs /spike/stub-model.mjs

ENV SPIKE_HERE=/spike
ENTRYPOINT ["/spike/container/entry.sh"]
