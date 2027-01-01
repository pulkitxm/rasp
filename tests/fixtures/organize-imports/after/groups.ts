"use client";

import path from "node:path";
import { item2, item10 } from "@shop/items";
import { useState } from "react";
import button from "@/ui/button";
import up from "../up";
import { a, type B, z } from "./near";
import type { Props } from "./types";

export const all = [z, a, path, useState, button, up, item10, item2] as const;
export type All = B | Props;
