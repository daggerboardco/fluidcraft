### Repository

- Tests that write a script and run it no longer fail now and then with "Text file busy":
  they write it with one helper, `test_scripts::write`, and a check finds tests that don't
  (#255).
