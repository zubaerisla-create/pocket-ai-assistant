import { ChatView } from "@/features/chat/chat-view";
import { getModels } from "@/lib/api";

export default async function NewChatPage() {
  return <ChatView conversationId={null} initial={[]} models={await getModels()} />;
}
