#!/bin/bash

BINARY_NAME="web-linux-aarch64"
rm -f "$BINARY_NAME"

TMP_PATH="$(realpath tmp)"
release_tag="$(
    wget \
        -S \
        --progress=bar:force:noscroll \
        -O "$TMP_PATH" \
        "https://github.com/jeffreyalanwang/madison-ext/releases/latest/download/$BINARY_NAME" \
        2>&1 | tee /dev/stderr | 
    {
        grep -Pom 1 \
            "(?<=https://github.com/jeffreyalanwang/madison-ext/releases/download/).+(?=/$BINARY_NAME)" 
        cat > /dev/null
    }
)"
chmod +x "$TMP_PATH"
echo "fetched $BINARY_NAME with tag $release_tag, temporarily stored at $TMP_PATH"

version_binary_name="$BINARY_NAME.$release_tag"
mv "$TMP_PATH" "$version_binary_name"
ln -s "$version_binary_name" "$BINARY_NAME"
echo "linked $version_binary_name to path $BINARY_NAME"

echo "restarting systemd service"
sudo systemctl restart madison-ext-web
