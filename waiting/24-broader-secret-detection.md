# broader-secret-detection

Planned for 0.3.0, released earlier if it is proven in time. rasp finds secrets as broadly as gitleaks (MIT, its rules may be taken over with the licence notice) and with fewer false alarms.
1. Every rule of the current gitleaks release, as data compiled into rasp, with its keywords as a first filter, so that `rasp check` over a project gets at most 3 percent slower (scripts/bench.py count). Rules, allow lists and entropy are settings in rasp.toml; rasp config migrate takes over .gitleaks.toml.
2. Random values behind names such as AUTH_SECRET (a measure of randomness), with examples and placeholders left out.
3. rasp check --history (or the name that fits the program): the same over the commits of a repository, with commit, file and line, fast on large histories.
4. A finding never prints the secret itself, only its beginning and length. Test values are built at run time, so that no scanner stops a push.
5. Compare with the released gitleaks on 50 public repositories, working tree and history: missing, added, time. Every difference explained. A docs page.
