#!/bin/sh
# Installs or updates netlane for the present user, without root rights.
# Usage: ./install.sh            install or update
#        ./install.sh --mirror   also install Screen Mirroring, for an Android phone
#        ./install.sh --remove   remove it. Games, settings and history stay
set -eu
cd "$(dirname "$0")"

data="${XDG_DATA_HOME:-$HOME/.local/share}"
programs="$HOME/.local/bin"
entry="$data/applications/netlane.desktop"
mirror="$data/applications/netlane-mirror.desktop"
icon="$data/icons/hicolor/256x256/apps/netlane.png"

if [ "${1:-}" = "--remove" ]; then
    if [ -e /var/lib/netlane/applied.json ]; then
        echo "netlane still limits your uploads. Undo that first: sudo $programs/netlane restore" >&2
        exit 1
    fi
    rm -f "$programs/netlane" "$programs/netlane-gui" "$programs/netlane-mirror" "$entry" "$mirror" "$icon"
    echo "netlane is removed. Your games, settings and history are still there."
    exit 0
fi

if [ "$(uname -m)" != x86_64 ]; then
    echo "This netlane is for 64-bit PCs (x86_64), and this is $(uname -m)." >&2
    exit 1
fi

mkdir -p "$programs" "$data/applications" "$(dirname "$icon")"
wanted="netlane netlane-gui"
# An update keeps it.
if [ "${1:-}" = "--mirror" ] || [ -e "$programs/netlane-mirror" ]; then
    wanted="$wanted netlane-mirror"
    cat > "$mirror" <<END
[Desktop Entry]
Type=Application
Name=Netlane Screen Mirroring
Comment=Show your Android phone on this PC
Exec="$programs/netlane-mirror"
Icon=$icon
Categories=Game;Utility;
Terminal=false
END
fi
for program in $wanted; do
    # A running program cannot be overwritten, but it can be replaced.
    cp "$program" "$programs/$program.new"
    chmod 755 "$programs/$program.new"
    mv -f "$programs/$program.new" "$programs/$program"
done
cp netlane.png "$icon"
cat > "$entry" <<END
[Desktop Entry]
Type=Application
Name=netlane
Comment=Find out why your game lags, and lower your ping
Exec="$programs/netlane-gui"
Icon=$icon
Categories=Game;Utility;Network;
Terminal=false
END

echo "By using netlane you agree to the terms in TERMS.txt. They are short and in plain words."
echo "netlane is installed. Open it from your list of programs, or run: $programs/netlane-gui"

# Without this, Linux only lets root send pings.
range="$(cat /proc/sys/net/ipv4/ping_group_range 2>/dev/null || echo '1 0')"
if [ "$(printf '%s' "$range" | awk -v g="$(id -g)" '{ print ($1 <= g && g <= $2) ? "yes" : "no" }')" = no ]; then
    echo
    echo "One more step: your Linux does not let programs send pings yet. Run once:"
    echo "  echo 'net.ipv4.ping_group_range = 0 2147483647' | sudo tee /etc/sysctl.d/60-netlane.conf"
    echo "  sudo sysctl --system"
fi
