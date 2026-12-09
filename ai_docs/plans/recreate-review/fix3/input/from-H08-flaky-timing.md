# From H08 for H12: 1 timing test fails under parallel load

`test_handoff_leakage.py` `test_scan_time_grows_linearly_with_the_input` failed 1 time under the load of 18 parallel jobs and passed 3 of 3 times alone. A test that needs a second run is not acceptable for the gate. H12 has permission to correct this 1 test: measure the scan with process CPU time (`time.process_time`) and not wall time, or measure a count of operations, so that load of other processes cannot change the result. Do not make the bound wider. Prove it with 10 runs of the file while the full runner runs.
