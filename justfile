# CosmicConnect — Build and Installation Commands
# Fork of https://github.com/cosmic-utils/accounts by BlancoBAM

# Default recipe - show available commands
default:
    @just --list

# Build all components
build:
    cargo build --release

# Build only the library
build-lib:
    cargo build --release --lib

# Build the daemon
build-daemon:
    cargo build --release -p accounts-daemon

# Build the GUI
build-gui:
    cargo build --release -p accounts-ui

# Run all tests
test:
    cargo test --lib

# Run clippy linting
lint:
    cargo clippy --all-targets --all-features -- -D warnings

# Format code
format:
    cargo fmt

# Clean build artifacts
clean:
    cargo clean

# ── Install ──────────────────────────────────────────────────────────────────

# Install daemon binary + systemd service (requires sudo)
install-daemon: build-daemon
    # Stop the service first so the binary is not busy
    -systemctl --user stop cosmic-accounts.service 2>/dev/null || true
    sudo cp target/release/accounts-daemon /usr/bin/
    sudo mkdir -p /usr/lib/systemd/user
    sudo cp accounts-daemon/data/cosmic-accounts.service /usr/lib/systemd/user/cosmic-accounts.service
    systemctl --user daemon-reload

# Install provider TOML configurations system-wide (requires sudo)
install-providers:
    sudo mkdir -p /usr/share/cosmic-connect/providers
    sudo cp accounts-daemon/data/providers/*.toml /usr/share/cosmic-connect/providers/
    @echo "Provider configs installed to /usr/share/cosmic-connect/providers/"
    @echo "Copy _custom_template.toml to ~/.config/cosmic-connect/providers/ to add custom providers."

# Install GUI binary + desktop resources (requires sudo)
install-gui: build-gui
    sudo cp target/release/accounts-ui /usr/bin/
    sudo mkdir -p /usr/share/applications
    sudo cp accounts-ui/resources/app.desktop /usr/share/applications/io.github.blancobam.CosmicConnect.desktop
    sudo mkdir -p /usr/share/icons/hicolor/scalable/apps
    sudo cp accounts-ui/resources/icons/hicolor/scalable/apps/icon.svg \
        /usr/share/icons/hicolor/scalable/apps/io.github.blancobam.CosmicConnect.svg 2>/dev/null || true
    sudo mkdir -p /usr/share/icons/hicolor/256x256/apps
    sudo cp resources/cosmic-connect-icon.png /usr/share/icons/hicolor/256x256/apps/io.github.blancobam.CosmicConnect.png
    sudo mkdir -p /usr/share/icons/hicolor/512x512/apps
    sudo cp resources/cosmic-connect-icon.png /usr/share/icons/hicolor/512x512/apps/io.github.blancobam.CosmicConnect.png

# Install everything (requires sudo)
install: build install-daemon install-providers install-gui
    @echo "CosmicConnect installed."
    @echo "Next steps:"
    @echo "  1. Edit /usr/share/cosmic-connect/providers/google.toml — add your client_id and client_secret"
    @echo "  2. systemctl --user enable --now cosmic-accounts.service"
    @echo "  3. Launch CosmicConnect from your app launcher"

# Uninstall all system files (requires sudo)
uninstall:
    sudo rm -f /usr/bin/accounts-daemon
    sudo rm -f /usr/bin/accounts-ui
    sudo rm -f /usr/lib/systemd/user/cosmic-accounts.service
    sudo rm -f /usr/share/applications/io.github.blancobam.CosmicConnect.desktop
    sudo rm -f /usr/share/icons/hicolor/scalable/apps/io.github.blancobam.CosmicConnect.svg
    sudo rm -f /usr/share/icons/hicolor/256x256/apps/io.github.blancobam.CosmicConnect.png
    sudo rm -f /usr/share/icons/hicolor/512x512/apps/io.github.blancobam.CosmicConnect.png
    sudo rm -rf /usr/share/cosmic-connect

# ── Development ───────────────────────────────────────────────────────────────

# Start the daemon service (user session)
start-daemon:
    systemctl --user enable cosmic-accounts.service
    systemctl --user start cosmic-accounts.service
    systemctl --user status cosmic-accounts.service --no-pager

# Stop the daemon service
stop-daemon:
    systemctl --user stop cosmic-accounts.service
    systemctl --user disable cosmic-accounts.service

# Check daemon status
status:
    systemctl --user status cosmic-accounts.service

# View daemon logs
logs:
    journalctl --user -u cosmic-accounts.service -f

# Run daemon in foreground with debug logging
dev-daemon:
    RUST_LOG=debug cargo run -p accounts-daemon

# Full workspace check
workspace-check:
    cargo check --workspace

# Generate documentation
docs:
    cargo doc --no-deps --open

# Development setup help
dev-setup:
    @echo "CosmicConnect Development Setup:"
    @echo "1. Install Rust: https://rustup.rs/"
    @echo "2. System dependencies:"
    @echo "   Ubuntu/Debian: sudo apt install libdbus-1-dev libsecret-1-dev pkg-config"
    @echo "   Fedora: sudo dnf install dbus-devel libsecret-devel"
    @echo "   Arch: sudo pacman -S dbus libsecret"
    @echo "3. Build: just build"
    @echo "4. Install: just install"
