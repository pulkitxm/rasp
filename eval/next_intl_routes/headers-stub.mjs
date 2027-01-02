export const sent = { headers: {}, cookies: {} };
export const headers = async () => new Headers(sent.headers);
export const cookies = async () => ({
  get: (name) =>
    Object.hasOwn(sent.cookies, name)
      ? { name, value: sent.cookies[name] }
      : undefined,
});
