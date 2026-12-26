useEffect(() => {
  subscribe();
}, [
  // the effect runs once
]);
useEffect(() => { subscribe(); }, [/* runs once */]);
useImperativeHandle(ref, () => { subscribe(); }, [ // runs once
]);
useEffect(() => {
  subscribe();
}, [id, // the value is new on every call
]);
useEffect(() => { subscribe(); }, []);
