"use client";

import { z, a, type B } from "./near";
import path from "node:path";
import { useState } from "react";
import button from "@/ui/button";
import up from "../up";
import { item10, item2 } from "@shop/items";
import type { Props } from "./types";

export const all = [z, a, path, useState, button, up, item10, item2] as const;
export type All = B | Props;
