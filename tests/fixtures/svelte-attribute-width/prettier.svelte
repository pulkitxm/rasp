<script>
  let a = 1;
</script>

<Comp
  id="obj80"
  animate={{ x: 1, yy: 'oooooooooooooooooooooooooooooooooooooooooooooooooooo' }}
/>

<Comp
  id="obj81"
  animate={{
    x: 1,
    yy: 'ooooooooooooooooooooooooooooooooooooooooooooooooooooo',
  }}
/>

<Comp
  id="call80"
  value={fn(aaaa, bbbb, 'cccccccccccccccccccccccccccccccccccccccccccccccccccc')}
/>

<Comp
  id="call81"
  value={fn(
    aaaa,
    bbbb,
    'ccccccccccccccccccccccccccccccccccccccccccccccccccccc',
  )}
/>

<Comp
  id="arrow80"
  onclick={() => fn(aaaa, 'dddddddddddddddddddddddddddddddddddddddddddddddddd')}
/>

<Comp
  id="arrow81"
  onclick={() =>
    fn(aaaa, 'ddddddddddddddddddddddddddddddddddddddddddddddddddd')}
/>

<Comp
  id="tern80"
  title={aaaa ? 'tttttttttttttttttttttttttttttttttttttttttttttttttttt' : 'bbbb'}
/>

<Comp
  id="tern81"
  title={aaaa
    ? 'ttttttttttttttttttttttttttttttttttttttttttttttttttttt'
    : 'bbbb'}
/>

<Comp
  id="and80"
  show={aaaa && bbbb && eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee}
/>

<Comp
  id="and81"
  show={aaaa &&
    bbbb &&
    eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee}
/>

<Comp
  id="arr80"
  class={['aaaa', 'ffffffffffffffffffffffffffffffffffffffffffffffffffffffffff']}
/>

<Comp
  id="arr81"
  class={[
    'aaaa',
    'fffffffffffffffffffffffffffffffffffffffffffffffffffffffffff',
  ]}
/>
