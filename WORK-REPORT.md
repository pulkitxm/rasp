# Speed and memory on huge projects (work in progress)

`rasp deadcode`, warm, output identical byte for byte: DefinitelyTyped 86.3 s to 11.4 s, kibana 117.6 s to 41.0 s, home-assistant/core 6.6 s to 3.2 s.
Tried and dropped: ordering the probe chains of the spelling dictionary (1.5% fewer instructions, no gain in time).
