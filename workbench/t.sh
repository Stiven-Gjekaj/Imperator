export CARGO_TARGET_DIR=$PWD/target/sessions/v2-network
cargo fmt -p $1; P=$1; shift
cargo test -p $P -j 3 "$@" > target/net.log 2>&1
grep -E "^error" -A14 target/net.log | head -80
grep -E "^test |^thread|panicked" -A4 target/net.log | grep -v "ok$" | head -90
grep "test result" target/net.log
! grep -qE "^error|FAILED" target/net.log && grep -q "test result: ok" target/net.log
