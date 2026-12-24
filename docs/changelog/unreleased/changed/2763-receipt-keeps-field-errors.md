- The egress receipt now keeps an error code that has a name after it, such as
  the field that could not be read. Before, a `verify_import` or
  `build_import_xml` that could not confirm its voucher window against Tally
  left no error in the receipt, and a `masters`, stock or company-settings read
  that failed on one field lost the cause that names the field. (#2763)
