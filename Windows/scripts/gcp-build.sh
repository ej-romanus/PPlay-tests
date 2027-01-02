#!/usr/bin/env bash
# Builds PPlay.exe (release, fat LTO) and PPlay-Windows.zip on a temporary Google Cloud 8-vCPU Linux VM,
# reusing cached Windows FFmpeg/libass/pptorrent DLLs when available, then deletes the VM automatically.
#
# Usage:
#   PPLAY_GCP_PROJECT=<your-gcp-project> Windows/scripts/gcp-build.sh [output-dir]
# Optional env vars:
#   PPLAY_GCP_ZONE=europe-west2-b
#   PPLAY_GCP_MACHINE=n2-standard-8
#   PPLAY_GCP_BUCKET=gs://<your-gcp-project>-pplay-build
#   PPLAY_MEDIA_URL=https://github.com/ej-romanus/PPlay-tests/raw/windows-media/media-windows.tar.gz
set -euo pipefail
cd "$(dirname "$0")/../.."

PROJECT="${PPLAY_GCP_PROJECT:?Set PPLAY_GCP_PROJECT to your Google Cloud project ID}"
ZONE="${PPLAY_GCP_ZONE:-europe-west2-b}"
REGION="${ZONE%-*}"
MACHINE="${PPLAY_GCP_MACHINE:-n2-standard-8}"
BUCKET="${PPLAY_GCP_BUCKET:-gs://${PROJECT}-pplay-build}"
MEDIA_URL="${PPLAY_MEDIA_URL:-https://github.com/ej-romanus/PPlay-tests/raw/windows-media/media-windows.tar.gz}"
OUT="${1:-build/windows-release}"
VM="pplay-win-build-$(date +%s)"

mkdir -p "$OUT"
WORK="$(mktemp -d)"
cleanup() {
    gcloud compute instances delete "$VM" --project="$PROJECT" --billing-project="$PROJECT" --zone="$ZONE" --quiet >/dev/null 2>&1 || true
    rm -rf "$WORK"
}
trap cleanup EXIT

echo "Archiving HEAD..."
git archive --format=tar.gz -o "$WORK/pplay-src.tar.gz" HEAD

if ! gcloud storage buckets describe "$BUCKET" --project="$PROJECT" --billing-project="$PROJECT" --quiet >/dev/null 2>&1; then
    gcloud storage buckets create "$BUCKET" --project="$PROJECT" --billing-project="$PROJECT" \
        --location="$REGION" --uniform-bucket-level-access --public-access-prevention --quiet
fi

gcloud storage cp "$WORK/pplay-src.tar.gz" "$BUCKET/pplay-src.tar.gz" --project="$PROJECT" --billing-project="$PROJECT" --quiet
gcloud storage rm "$BUCKET/build-done.txt" --project="$PROJECT" --billing-project="$PROJECT" --quiet >/dev/null 2>&1 || true

cat >"$WORK/startup.sh" <<EOF
#!/usr/bin/env bash
set -euo pipefail
mkdir -p /work
exec > >(tee -a /work/build.log) 2>&1
export HOME=/root RUSTUP_HOME=/work/rustup CARGO_HOME=/work/cargo PPLAY_MEDIA=/work/media
export DEBIAN_FRONTEND=noninteractive
finish() {
    local rc=\$?
    echo "\$rc" > /work/build-done.txt
    gcloud storage cp /work/build.log "$BUCKET/build.log" --quiet || true
    gcloud storage cp /work/build-done.txt "$BUCKET/build-done.txt" --quiet || true
    shutdown -h now || true
}
trap finish EXIT

apt-get update -qq
apt-get install -y --no-install-recommends curl ca-certificates xz-utils zip build-essential pkg-config

mkdir -p /opt/llvm-mingw /work/pplay /work/media
curl -fsSL https://github.com/mstorsjo/llvm-mingw/releases/download/20261215/llvm-mingw-20261215-ucrt-ubuntu-22.04-x86_64.tar.xz \
    | tar xJ -C /opt/llvm-mingw --strip-components=1
curl -fsSL https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain stable
export PATH="/opt/llvm-mingw/bin:\$CARGO_HOME/bin:\$PATH"
rustup target add x86_64-pc-windows-gnullvm

gcloud storage cp "$BUCKET/pplay-src.tar.gz" /work/pplay-src.tar.gz --quiet
tar xzf /work/pplay-src.tar.gz -C /work/pplay
curl -fsSL "$MEDIA_URL" | tar xzf - -C /work/media

cd /work/pplay/Windows
cargo build --release --target x86_64-pc-windows-gnullvm -p pplay-app

mkdir -p /work/bundle/PPlay
cp target/x86_64-pc-windows-gnullvm/release/pplay.exe /work/bundle/PPlay/PPlay.exe
cp /work/media/windows/bin/*.dll /work/bundle/PPlay/
cp /work/pplay/Libraries/Torrents/LICENSES.txt /work/bundle/PPlay/LICENSES-Torrents.txt
(cd /work/bundle && zip -9 -r /work/PPlay-Windows.zip PPlay)

gcloud storage cp /work/PPlay-Windows.zip "$BUCKET/PPlay-Windows.zip" --quiet
gcloud storage cp /work/bundle/PPlay/PPlay.exe "$BUCKET/PPlay.exe" --quiet
EOF

echo "Launching temporary $MACHINE VM ($VM) in $ZONE (auto-deletes after 45 min)..."
CLOUDSDK_CORE_INTERACTIVE_UX_STYLE=OFF gcloud compute instances create "$VM" \
    --project="$PROJECT" --billing-project="$PROJECT" --zone="$ZONE" \
    --machine-type="$MACHINE" --boot-disk-size="60GB" --boot-disk-type="pd-ssd" \
    --image-family="ubuntu-2404-lts-amd64" --image-project="ubuntu-os-cloud" \
    --scopes="storage-rw" --max-run-duration="2700s" --instance-termination-action="DELETE" \
    --metadata-from-file="startup-script=$WORK/startup.sh" --quiet

echo "Waiting for release build..."
for _ in $(seq 1 120); do
    if gcloud storage ls "$BUCKET/build-done.txt" --project="$PROJECT" --billing-project="$PROJECT" --quiet >/dev/null 2>&1; then
        gcloud storage cp "$BUCKET/build-done.txt" "$WORK/build-done.txt" --project="$PROJECT" --billing-project="$PROJECT" --quiet
        gcloud storage cp "$BUCKET/build.log" "$OUT/build.log" --project="$PROJECT" --billing-project="$PROJECT" --quiet
        rc="$(cat "$WORK/build-done.txt")"
        if [ "$rc" != "0" ]; then
            tail -n 50 "$OUT/build.log"
            exit "$rc"
        fi
        gcloud storage cp "$BUCKET/PPlay-Windows.zip" "$BUCKET/PPlay.exe" "$OUT/" --project="$PROJECT" --billing-project="$PROJECT" --quiet
        echo "Saved release bundle to $OUT/PPlay-Windows.zip and $OUT/PPlay.exe"
        exit 0
    fi
    sleep 15
done
echo "Timed out waiting for $VM" >&2
exit 1
