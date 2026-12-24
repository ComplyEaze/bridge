- Rows and voucher counts held from a first page now belong to the exact company they were read
  from, by name, number and book start as well as `company_guid`. After switching to another
  company with the same GUID, as the parts of a company split by year have, a later page is
  refused or read afresh, never answered with the first company's rows (#2769).
