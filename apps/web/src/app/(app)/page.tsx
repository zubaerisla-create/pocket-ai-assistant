import { ChatView } from "@/features/chat/chat-view";
import { getGuestStatus, getMe, getModels } from "@/lib/api";

export default async function NewChatPage() {
  const me = await getMe();
  const [models, guest] = await Promise.all([
    getModels(),
    me ? Promise.resolve(null) : getGuestStatus(),
  ]);
  return <ChatView conversationId={null} initial={[]} models={models} guest={guest} />;
}
