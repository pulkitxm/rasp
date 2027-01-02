# cached-behind-a-setup-task (CCH)

State: work in progress, not compiled yet.

Design: every task behind a setup task has two keys. The plain one is as before. The early one is the key as a fresh machine works it out: programs that the setup tasks in front brought are seen as they were before the setup ran, and the system, its version and the processor are added. A result is stored under the plain key, and a small file under the early key points to it. New file src/pipeline/brought.rs.
