# more-html-rules

Planned for 0.3.0, released earlier if it is proven in time. The BASE brought many HTML and CSS rules of Biome. Close what is left:
1. Every rule of html-validate (MIT) and of Biome's HTML set that the BASE lacks: list them, then build them in order of what 100 public projects really contain. Same names where rasp's system allows it, messages in clear words, safe fixes where one right answer exists.
2. The HTML style settings of Biome's formatter that are missing, selfCloseVoidElements first.
3. HTML inside Astro, Vue, Svelte and templates: no false alarm on template syntax; what cannot be judged is left out.
4. Compare with the released html-validate and Biome on 100 public projects: missing, added, time. Every difference explained. A page for each rule with a wrong and a right example that were run. rasp config migrate takes over .htmlvalidate.json.
Nothing gets slower when the rules are off (limit 3 percent, scripts/bench.py count).
