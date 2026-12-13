// Each handoff gets a fresh worker name. The two tabs can arrive in either order.
// Keep the bookmark port only until the editor asks for it.
let editor, picker;
setTimeout(() => self.close(), 5000); // One tab may disappear before joining.
self.onconnect = ({ports:[tab]}) => {
  tab.onmessage = ({ports}) => {
    if (ports.length) picker = ports[0];
    else editor = tab;
    if (editor && picker) {
      editor.postMessage(null, [picker]);
      self.close();
    }
  };
};
