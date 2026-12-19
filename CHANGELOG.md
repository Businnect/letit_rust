# Changelog

## 0.0.1

- Articles without a cover can be read: `cover` is now an `Option`.
- Job type, category and experience values are sent the way the server reads them: `FULLTIME`, `PARTTIME`, `CUSTOMERSUPPORT`, `HUMANRESOURCE` and `NOEXPERIENCEREQUIRED`.
- Added the job statuses `PENDING_REVIEW` and `REJECTED`.
- The tests use a local mock instead of the live API.
