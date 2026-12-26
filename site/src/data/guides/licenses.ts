import type { CommandGuide } from "../commands";

const start = `$ rasp licenses | head -5
MIT License

Copyright (c) 2026 Pulkit

Permission is hereby granted, free of charge, to any person obtaining a copy`;

const guide: CommandGuide = {
  group: "Setup",
  lead: "`rasp licenses` prints the license of rasp and every license, copyright notice and acknowledgement of the third-party code and data inside the binary. The text travels with the binary, so it is there however rasp was installed.",
  sections: [
    {
      title: "How it works",
      blocks: [
        "The command prints the file `LICENSE` and then the file `THIRD-PARTY-LICENSES.txt` of the release the binary was built from. Every release archive and package carries the same two files. It reads no project and no configuration, and needs no network.",
        "A summary of the same information, with every project and crate and its license, is on the [Licenses](/docs/licenses/) page.",
      ],
    },
    {
      title: "Output and exit codes",
      blocks: [
        "The text is long, so send it to a pager or a file:",
        { code: start },
        "The exit code is `0`.",
      ],
    },
    {
      title: "Recipes",
      blocks: [
        {
          recipes: [
            {
              command: "rasp licenses | less",
              text: "Read the notices.",
            },
            {
              command: "rasp licenses > THIRD-PARTY-LICENSES.txt",
              text: "Keep a copy next to a binary you pass on.",
            },
          ],
        },
      ],
    },
  ],
  related: [
    { href: "/docs/licenses/", label: "Licenses" },
    { href: "/docs/commands/", label: "All commands" },
  ],
};

export default guide;
