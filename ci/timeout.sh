# Sourced by the ci/ scripts (TAKOAI-177). `with_timeout SECS CMD...` runs
# CMD with a hard time limit. macOS ships no `timeout`, so this is perl
# (always present). CMD runs in its own process group; on timeout the whole
# group gets SIGTERM, then SIGKILL 2 s later, so children (cargo's test
# binaries) die too. Ctrl-C / SIGTERM to the wrapper is forwarded the same
# way. Exit status: CMD's, or 124 on timeout (like GNU timeout).
#
# The wrapper polls (every 0.1 s) instead of using alarm(): perl restarts a
# blocking waitpid after SIGALRM, so an alarm handler never ran (seen in
# TAKOAI-177's first capture).
with_timeout() {
  local secs=$1
  shift
  perl -MPOSIX=:sys_wait_h -MTime::HiRes=time,sleep -e '
    my $secs = shift;
    my $pid = fork() // die "fork: $!";
    if ($pid == 0) { setpgrp(0, 0); exec { $ARGV[0] } @ARGV or die "exec $ARGV[0]: $!\n"; }
    my $stop = sub { kill "TERM", -$pid; sleep 2; kill "KILL", -$pid; waitpid($pid, 0); };
    $SIG{INT} = $SIG{TERM} = sub { $stop->(); exit 130 };
    my $deadline = time + $secs;
    while (waitpid($pid, WNOHANG) == 0) {
      if (time >= $deadline) {
        print STDERR "::error::timed out after ${secs} s: @ARGV\n";
        $stop->();
        exit 124;
      }
      sleep 0.1;
    }
    exit(($? & 127) ? 128 + ($? & 127) : $? >> 8);
  ' "$secs" "$@"
}

# `stay_awake "$@"` at the top of a script re-runs it under macOS's built-in
# `caffeinate -i -s` (TAKOAI-177). With the screen locked and the display
# off the Mac sleeps and only runs in short maintenance windows ("DarkWake
# from Deep Idle" / "Entering Sleep state due to 'Maintenance Sleep'" in
# `pmset -g log`); every process freezes in between. That is what stretched
# an 8 s SyncTest step to 17 min in M5 and a 30 s capture to 16 min here.
# `-i` alone (no idle sleep) does not stop the drop back from a DarkWake;
# `-s` (no system sleep, honoured on AC power) does. The assertion ends with
# the script and never wakes the display. No-op off macOS or when nested.
stay_awake() {
  if [[ $(uname) == Darwin && -z ${ONI_AWAKE:-} ]] && command -v caffeinate >/dev/null; then
    ONI_AWAKE=1 exec caffeinate -i -s "$0" "$@"
  fi
}
