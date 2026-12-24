import { createContext } from "react";

/** True while the setup checklist shows the install or Start Dota 2 action, so the Idle Board does not repeat it. */
export const SetupActionShown = createContext(false);
