import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.dont_write_bytecode = True
RESUME = Path(__file__).resolve().parent.parent
sys.path[:0] = [str(RESUME), str(RESUME.parent / "workflow")]

import resume

ENDED_PID = 999999
LOCKS = (("slot-1", "wf-mine"), ("engine-godot", "wf-mine"), ("engine-xcode", "wf-other"))


class TakeOver(unittest.TestCase):
    def test_a_resume_takes_over_the_engine_lock_of_its_own_fire_only(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            for name, fire in LOCKS:
                held = {"pid": ENDED_PID, "id": fire, "record": f"{fire}.md"}
                (Path(folder) / name).write_text(json.dumps(held))
            claim = {"id": "wf-mine", "record": "wf-mine.md"}
            taken = resume.take_over_locks(Path(folder) / "slot-1", claim)
        self.assertEqual([lock.name for lock in taken], ["slot-1", "engine-godot"])


if __name__ == "__main__":
    unittest.main()
