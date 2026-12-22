- `masters` says in `for_payroll` whether Tally marks each cost centre as payroll: `yes`, `no`, or
  `not_stated` when Tally sent no mark for that row. Any other value is refused as
  `masters_row_field_invalid:for_payroll`. A `yes` row is an employee or an employee group, and Bridge
  does not say which, so employee names are in the answer; `mask_parties` masks them as it masks every
  cost centre's name. The longer row lowers the most cost centres read at once from 1,037 to 1,030.
  PARTIAL: tested on answers a lab script captured from two synthetic books on TallyPrime 7.2; Bridge
  has not sent the changed request to a live book (#2760).
