# Build the DeluluLang toolchain in a container, and ship only the binary.
#
# **STATUS: built by hand on GitHub** — `.github/workflows/container.yml` (workflow_dispatch). Written
# 2026-08-07 and never built until 2026-09-28, when the first build (run 36399908461) FAILED: this file
# copied only `crates/`, and `delulu` embeds `skills/` and `examples/` at compile time (10 errors,
# `couldn't read …`). It also built the default, Python-embedding binary while saying below that it
# does not. Both are fixed here, and the next run (36400717604) PASSED: the image answered `delulu
# 1.0.0`, ran a program granted the console, and refused it (DL0703) without the grant. Dockerfiles fail
# for reasons invisible by reading; build this one again after any change to what the build embeds.
#
# Two stages, because the build needs a Rust toolchain and the result does not. The binary is the
# portable one the release ships (`--no-default-features --features net`, `scripts/package-toolchain.sh`):
# no embedded Python — a default build imports one specific libpython, which this runtime image does
# not have (INSTALL.md) — and the network client, so the runtime layer is genuinely small.

# ---- build ------------------------------------------------------------------------------------
# Both images are pinned by digest (D-V2-260), so a moved tag cannot change what is built from or shipped on.
# `rust-toolchain.toml` still decides the compiler: rustup honours it over the image's own.
FROM rust:1-bookworm@sha256:ee8a3230f0354f37138a93947f3e75893448215e160623e125340aa2da114b1d AS build

WORKDIR /src

# Copy the manifests first so dependency compilation caches independently of source edits.
COPY Cargo.toml Cargo.lock rust-toolchain.toml ./
COPY crates/ crates/
# Embedded at compile time (`include_str!`): `delulu skill` prints the Agent Skill and `delulu examples`
# the example programs, from the binary itself.
COPY skills/ skills/
COPY examples/ examples/

# `--locked` refuses to update Cargo.lock. In a container build that is the difference between
# reproducing the tested dependency set and quietly resolving a newer one.
RUN cargo build --release --locked -p delulu --no-default-features --features net

# ---- runtime ----------------------------------------------------------------------------------
FROM debian:bookworm-slim@sha256:8fc23199a66929a35c183c2592c022cd5a99f07fd512fc0e1b9cee4b7329fe2c AS runtime

# The network client verifies TLS against the platform's trust roots (D-V2-30), and a slim image has none.
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/*

# `delulu run` executes user programs and needs no privileges to do it: the language's whole model is
# that a program holds only what it is granted on the command line. Running as a non-root user costs
# nothing here and removes the most common container footgun.
RUN useradd --create-home --shell /bin/bash delulu
USER delulu
WORKDIR /home/delulu/work

COPY --from=build /src/target/release/delulu /usr/local/bin/delulu
COPY --chown=delulu:delulu LICENSE NOTICE /usr/local/share/delulu/

# A container that cannot answer `--version` is a container that failed silently at COPY time.
RUN delulu --version

ENTRYPOINT ["delulu"]
CMD ["--help"]
