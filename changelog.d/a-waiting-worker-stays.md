- The watchdog no longer stops a quiet worker while a background program of
  that worker runs, for up to 6 hours after its last progress. The
  orchestrator gets 1 message that names the program, how long it runs, and
  when the watchdog stops the worker and with it the program. Before, a worker
  that waited for its own long test was stopped after 30 minutes. The message
  about a worker without progress now also says when the watchdog stops it.
