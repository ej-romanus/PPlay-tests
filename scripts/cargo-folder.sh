# For scripts that build the Rust in Libraries/. Read it after the tools' env.sh, with ROOT set.
#
# Cargo doesn't tell two copies of PPlay on one Mac apart: in a folder they share, it takes what the other one built for up to
# date, and the app gets a core that doesn't fit it. So each copy has a folder of its own, except where the tools are only its own.
case ${CARGO_TARGET_DIR:-} in
"" | "$ROOT"/*) ;;
*) export CARGO_TARGET_DIR="$CARGO_TARGET_DIR-$(basename "$ROOT")-$(cksum <<<"$ROOT" | cut -d' ' -f1)" ;;
esac
