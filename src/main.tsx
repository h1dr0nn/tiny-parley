import "@fontsource-variable/inter";
import { createRoot } from "react-dom/client";
import { App } from "./App";
import "./styles.css";
import "./phone.css";

createRoot(document.getElementById("root") as HTMLElement).render(<App />);
