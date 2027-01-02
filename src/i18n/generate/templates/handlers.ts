export type Handlers = {
  readonly onError?: ((error: Error) => void) | undefined;
  readonly getMessageFallback?:
    | ((about: {
        key: string;
        namespace?: string | undefined;
        error: Error;
      }) => string)
    | undefined;
};

export const handlers: Handlers = {};
