# Albatapp : portail privé du Zima. Construit par GitHub Actions, publié sur ghcr.io/cedwik/albatapp.
FROM rust:1.88-slim-bookworm AS build
WORKDIR /src
COPY portail/Cargo.toml portail/Cargo.lock ./
COPY portail/src ./src
RUN cargo build --release --locked

# Image finale minimale : pas de shell, pas de gestionnaire de paquets, pas de compte root.
FROM gcr.io/distroless/cc-debian12:nonroot
ARG AL_BUILD=0
ARG AL_DATE=""
ENV AL_BUILD=$AL_BUILD AL_DATE=$AL_DATE PORTAIL_WEB=/app/web PORTAIL_PORT=8470
COPY --from=build /src/target/release/albatapp-portail /app/albatapp-portail
COPY web /app/web
EXPOSE 8470
ENTRYPOINT ["/app/albatapp-portail"]
