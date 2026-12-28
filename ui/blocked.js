'use strict';
const target = new URLSearchParams(location.search).get('u') ?? '';
$('#address').textContent = target;
$('#away').onclick = () => send('back');
$('#proceed').onclick = () => send('proceed', { url: target });
