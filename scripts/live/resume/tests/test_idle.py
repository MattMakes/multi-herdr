import contextlib
import sys
import unittest
from datetime import datetime, timezone
from pathlib import Path
from unittest import mock

sys.dont_write_bytecode = True
RESUME = Path(__file__).resolve().parent.parent
sys.path[:0] = [str(RESUME), str(RESUME.parent / "workflow")]

import resume
from player import IDLE_LIMIT_SECS, Pace, Script

UNUSED_STEPS = ("run_of", "require_open_run", "port_of", "job_of", "stage_of", "running_host", "recall")
ANSWERED_STEPS = {
    "started_at": lambda run: datetime.now(timezone.utc),
    "limit_before": lambda run: 600,
    "slot_of": lambda job, port: contextlib.nullcontext(),
    "facts_of": lambda job, stage, clock: {"tester": ""},
    "announce_takeover": lambda player, clock: None,
    "outcome_at_the_end": lambda player, deadline: "settled",
    "record": lambda job, stage, facts: 0,
}


def takeover_with_no_fire(player: mock.MagicMock) -> contextlib.ExitStack:
    script = Script({"id": "wf-stub"}, Path("."), "", Pace())
    patches = contextlib.ExitStack()
    steps = {name: mock.MagicMock() for name in UNUSED_STEPS}
    patches.enter_context(mock.patch.multiple(resume, Player=player, **steps, **ANSWERED_STEPS))
    patches.enter_context(mock.patch.multiple(resume.fire, handle_stops=mock.DEFAULT, stop_fire=mock.DEFAULT))
    patches.enter_context(mock.patch.object(resume.fire, "script_for", lambda job, stage, tester: script))
    patches.enter_context(mock.patch.object(resume.evidence, "WORKFLOWS", resume.evidence.WORKFLOWS))
    return patches


def idle_secs_after_a_takeover(*options: str) -> float:
    player = mock.MagicMock()
    argv = ["resume.py", "/run/a-b", "--limit", "700", *options]
    patches = takeover_with_no_fire(player)
    with patches, mock.patch.object(sys, "argv", argv):
        resume.main()
    return player.call_args.args[2].pace.idle


class IdleLimit(unittest.TestCase):
    def test_idle_minutes_set_the_quiet_time_that_ends_the_fire(self) -> None:
        self.assertEqual(idle_secs_after_a_takeover("--idle", "40"), 2400)

    def test_without_idle_the_fire_keeps_its_own_limit(self) -> None:
        self.assertEqual(idle_secs_after_a_takeover(), IDLE_LIMIT_SECS)


if __name__ == "__main__":
    unittest.main()
