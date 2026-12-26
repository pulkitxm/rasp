const a = (domain: string) => (slot: string | undefined) => `
     a { color: ${red} }
    `;
const a = (domain: string) => (slot: string | undefined) => css`
     a { color: ${red} }
     b { color: ${red} }
    `;
class A {
  renderDomainIcon = (domain: string) => (slot: string | undefined) => html`
      <img slot=${ifDefined(slot)} alt="an icon that stands for the domain" src="./icons/domain.svg" />
    `;
}
f((domain: string) => (slot: string | undefined) => css`
     a { color: ${red} }
    `);
f(({ domain }) => ({ slot }) =>
 `
     a { color: ${red} }
    `);
const aaaa = (domain: string) => (slot: string | undefined, b) => `a { color: ${redddddddddd} }`;
