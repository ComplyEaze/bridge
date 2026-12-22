- The egress receipt now keeps every error that names a field after its code.
  Before, a `verify_import` that could not match its two readings left no error
  in the receipt, and a `masters`, stock or company-settings read that failed on
  one field lost the name of that field. (#2763)
