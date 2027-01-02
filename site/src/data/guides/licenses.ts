import type { CommandGuide } from "../commands";

const start = `$ rasp licenses | head -5
MIT License

Copyright (c) 2026 Pulkit

Permission is hereby granted, free of charge, to any person obtaining a copy`;

const guide: CommandGuide = {
  group: "Setup",
  lead: "rasp is free software and contains code from other projects. `rasp licenses` prints the license of rasp and the licenses and copyright notices of all that code. You need it when your company asks what is inside, or when you pass the binary on.",
  sections: [
    {
      title: "How it works",
      blocks: [
        "The text is inside the binary, so the command needs no network, no project and no configuration. It prints the file `LICENSE` and then the file `THIRD-PARTY-LICENSES.txt`. Every release archive and package has the same two files.",
        "The page [Licenses](/docs/licenses/) lists every project and its license in short.",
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
