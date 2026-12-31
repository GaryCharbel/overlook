import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import App from "./App";
import { followWindowFocus } from "./app/focus";
import "./ui/tokens.css";
import "./ui/base.css";
import "./ui/components.css";
import "./app/shell.css";
import "./features/setup/setup.css";
import "./features/repos/repos.css";
import "./features/pulls/pulls.css";
import "./features/branches/branches.css";
import "./features/graph/graph.css";

followWindowFocus();

const root = document.getElementById("root");
if (!root) throw new Error("Missing #root element in index.html");

createRoot(root).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
