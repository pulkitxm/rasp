import os
import json


def total(lines, seen=[]):
    breakpoint()
    return sum(line["cents"]*line["count"] for line in lines)
