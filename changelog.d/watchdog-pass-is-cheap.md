- `horch ledger watch` uses less than 1 percent of a core while nothing
  happens. It no longer searches the plugin folders in each pass, which took 6
  to 9 percent of a core for the whole life of a fleet.
