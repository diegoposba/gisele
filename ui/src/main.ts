import { mount } from 'svelte';
import './styles.css';
import App from './App.svelte';
import { startTheme } from './theme';

const target = document.getElementById('app');
if (!target) throw new Error('#app introuvable');

startTheme();

export default mount(App, { target });
