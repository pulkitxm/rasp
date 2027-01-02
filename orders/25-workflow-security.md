# workflow-security

Planned for 0.3.0, released earlier if it is proven in time. rasp checks the security of GitHub workflows and actions, as zizmor (MIT, its audits may be taken over with the licence notice) does: template injection, dangerous triggers, too wide permissions, unpinned actions and images, credentials that stay in the checkout, cache poisoning, secrets that are passed on, known weak actions (only with the network, and said clearly when it is missing), and the rest of its list.
1. Rules in rasp's own rule system: names, levels, [rules] in rasp.toml, ignore comments, page for each rule with a wrong and a right example that were run, safe automatic fixes where there is exactly one right answer.
2. What works without a network is on with preset = "strict"; nothing gets slower when it is off (limit 3 percent, scripts/bench.py count).
3. Compare with the released zizmor on 100 public repositories, including composite actions and reusable workflows: missing, added, time. Every difference explained. rasp config migrate takes over zizmor.yml.
4. Run it on rasp's own repository and write down what it finds there; repair nothing in the workflows that release something, only list it.
