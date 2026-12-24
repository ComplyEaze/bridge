- `masters` counts the godowns, units, stock groups, stock items, cost centres or cost categories of
  a book whose master-alteration mark is past that kind's size limit (1,152, 1,168, 1,160, 489, 1,030
  and 1,264) instead of refusing it on the mark. It sends one counting request for each 4,000
  AlterIDs, then reads the whole list when the count is at most the same number. A larger count, of any
  kind but stock items, is refused as `masters_too_large`, and its `size` now carries `counted_items` and `limit_items`. A
  list with any other number of rows than were counted is refused as `masters_bound_premise_violated`.
  A mark above 400,000, and a book past the size limit that holds none of that kind, are refused as
  `masters_census_refused`. PARTIAL: tested on captured answers, cut, joined or repeated where no
  capture has the size needed; Bridge ran the counted read live on one synthetic book only, and
  the whole lists it returned held one to three rows (part of #2753).
