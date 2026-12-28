- The watchdog, the mail courier, `horch ledger status` and the telemetry
  collector read a large task ledger faster. The upgrade to schema 16 adds 9
  indexes, so their most frequent queries no longer read whole tables. The
  indexes add about 1 second to that upgrade on a ledger of 400 MB.
