export class NextRequest {
  constructor(url, { headers, basePath }) {
    const parsed = new URL(url);
    this.url = parsed.href;
    this.headers = new Headers(headers);
    this.nextUrl = {
      basePath,
      pathname: parsed.pathname.slice(basePath.length) || "/",
      search: parsed.search,
      protocol: parsed.protocol,
    };
    const pairs = (this.headers.get("cookie") ?? "")
      .split("; ")
      .filter(Boolean)
      .map((pair) => pair.split(/=(.*)/s));
    const values = new Map(
      pairs.map(([name, value]) => [name, { name, value }]),
    );
    this.cookies = {
      has: (name) => values.has(name),
      get: (name) => values.get(name),
    };
  }
}

export class NextResponse {
  headers = new Headers();
  cookies = {
    set: (name, value, { path, domain, maxAge, sameSite, secure }) => {
      const options = [
        `Path=${path}`,
        maxAge !== undefined && `Max-Age=${maxAge}`,
        domain && `Domain=${domain}`,
        secure && "Secure",
        `SameSite=${sameSite}`,
      ];
      this.headers.append(
        "Set-Cookie",
        [
          `${name}=${encodeURIComponent(value)}`,
          ...options.filter(Boolean),
        ].join("; "),
      );
    },
  };
  constructor(status) {
    this.status = status;
  }
  static next(options) {
    return new NextResponse(200).passing(options);
  }
  static rewrite(url, options) {
    const response = new NextResponse(200).passing(options);
    response.headers.set("x-middleware-rewrite", String(url));
    return response;
  }
  static redirect(url) {
    const response = new NextResponse(307);
    response.headers.set("Location", String(url));
    return response;
  }
  passing(options) {
    for (const [name, value] of options?.request.headers ?? [])
      this.headers.set(`x-middleware-request-${name}`, value);
    return this;
  }
}
